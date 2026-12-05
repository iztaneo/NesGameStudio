use eframe::egui::{self, Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::editors::level_actions::{LevelBrushTool, LevelEditorState, LevelSidebarTab};
use crate::editors::world_actions::WorldEditorState;
use crate::graphics::AutoMemoryMapper;
use crate::levels::{
    CellCollisionKind, CellGraphicRef, LevelGraphicTile, MapCell, MetatileDefinition, TileSubRef,
};
use crate::project::NgsProject;
use crate::world::commands::attach_level;
use crate::world::ids::{GraphicAssetId, LevelId, MetatileId, NodeId};
use crate::world::model::NodeKind;

fn tile_palette_colors(palette_idx: u8) -> [Color32; 4] {
    match palette_idx & 0x03 {
        0 => [
            Color32::from_rgb(22, 26, 36),
            Color32::from_rgb(56, 152, 82),
            Color32::from_rgb(112, 214, 118),
            Color32::from_rgb(218, 245, 190),
        ],
        1 => [
            Color32::from_rgb(22, 26, 36),
            Color32::from_rgb(148, 86, 52),
            Color32::from_rgb(212, 140, 84),
            Color32::from_rgb(248, 216, 160),
        ],
        2 => [
            Color32::from_rgb(22, 26, 36),
            Color32::from_rgb(48, 108, 198),
            Color32::from_rgb(96, 178, 245),
            Color32::from_rgb(210, 240, 255),
        ],
        _ => [
            Color32::from_rgb(22, 26, 36),
            Color32::from_rgb(125, 95, 175),
            Color32::from_rgb(190, 145, 235),
            Color32::from_rgb(245, 225, 255),
        ],
    }
}

fn collision_color(kind: CellCollisionKind) -> Option<(Color32, &'static str)> {
    match kind {
        CellCollisionKind::Empty => None,
        CellCollisionKind::Solid => Some((Color32::from_rgba_unmultiplied(235, 75, 75, 130), "S")),
        CellCollisionKind::OneWayUp => {
            Some((Color32::from_rgba_unmultiplied(245, 200, 70, 140), "^"))
        }
        CellCollisionKind::Ladder => {
            Some((Color32::from_rgba_unmultiplied(120, 225, 130, 140), "H"))
        }
        CellCollisionKind::Hazard => {
            Some((Color32::from_rgba_unmultiplied(255, 95, 195, 150), "!"))
        }
        CellCollisionKind::Water => {
            Some((Color32::from_rgba_unmultiplied(70, 165, 250, 130), "~"))
        }
        CellCollisionKind::TriggerOnly => {
            Some((Color32::from_rgba_unmultiplied(185, 130, 255, 135), "T"))
        }
    }
}

impl LevelEditorState {
    pub fn ui(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, project: &mut NgsProject) {
        self.ensure_active_level_selected(&project.world);

        // 1. Prominent Node <---> Level Binding Banner at the top
        egui::TopBottomPanel::top("ngs_level_binding_banner")
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(24, 30, 44))
                    .inner_margin(Margin::symmetric(16.0, 10.0)),
            )
            .show_inside(ui, |ui| {
                self.render_node_level_binding_banner(ui, project);
            });

        // If the selected node has NO LevelDefinition attached yet, show a spacious, crystal-clear Binding View!
        if self.active_level_id.is_none() {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().inner_margin(Margin::same(28.0)))
                .show_inside(ui, |ui| {
                    self.render_unlinked_node_binding_screen(ui, project);
                });
            return;
        }

        // 2. Spacious, uncluttered 1-row Map Tool Bar
        egui::TopBottomPanel::top("ngs_level_studio_toolbar")
            .resizable(false)
            .frame(egui::Frame::none().inner_margin(Margin::symmetric(16.0, 8.0)))
            .show_inside(ui, |ui| {
                self.render_spacious_toolbar(ui, project);
            });

        // 3. Single clean 3-tabbed Right Sidebar (`Capas y Tiles` | `Vinculacion` | `Celda / Tile 8x8`)
        //    leaving maximum open space for the 2D Map Canvas!
        egui::SidePanel::right("ngs_level_studio_tabbed_sidebar")
            .resizable(true)
            .default_width(335.0)
            .min_width(295.0)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(22, 25, 34))
                    .inner_margin(Margin::symmetric(14.0, 10.0)),
            )
            .show_inside(ui, |ui| {
                self.render_tabbed_right_sidebar(ui, project);
            });

        // 4. Open, spacious 2D World-Coordinate Map Canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(Margin::symmetric(10.0, 6.0)))
            .show_inside(ui, |ui| {
                self.render_center_map_canvas(ui, project);
            });
    }

    fn render_node_level_binding_banner(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 6.0);

        // Find either explicitly bound node or first node referencing `active_level_id`
        let resolved_node_id: Option<NodeId> = self.bound_node_id.clone().or_else(|| {
            let lv_id = self.active_level_id.as_ref()?;
            project
                .world
                .nodes
                .values()
                .find(|n| n.level_id.as_ref() == Some(lv_id))
                .map(|n| n.id.clone())
        });

        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                Color32::from_rgb(130, 210, 255),
                RichText::new("VINCULACION NODO <-> NIVEL:").strong(),
            );

            if let Some(nid) = &resolved_node_id {
                if let Some(node) = project.world.nodes.get(nid) {
                    ui.label(
                        RichText::new(format!(
                            "Nodo: [ {:?} ] {} ({})",
                            node.kind, node.display_name, nid
                        ))
                        .strong()
                        .color(Color32::WHITE),
                    );
                }
            } else {
                ui.weak("Sin nodo seleccionado");
            }

            ui.label(RichText::new("<===>").strong().color(Color32::from_rgb(255, 215, 90)));

            if let Some(lv_id) = &self.active_level_id {
                if let Some(lv) = project.world.levels.get(lv_id) {
                    ui.colored_label(
                        Color32::from_rgb(105, 240, 165),
                        RichText::new(format!(
                            "Nivel: {} ({}x{} px | Perfil: {})",
                            lv_id,
                            lv.bounds.pixel_width(),
                            lv.bounds.pixel_height(),
                            lv.gameplay_profile
                        ))
                        .strong(),
                    );
                }
            } else {
                ui.colored_label(
                    Color32::from_rgb(250, 190, 90),
                    RichText::new("Este nodo aun no tiene un mapa vinculado").strong(),
                );
            }

            ui.separator();
            if ui.button("Abrir Ventana Visor de Nodos").clicked() {
                self.request_switch_to_world_studio = true;
            }
        });
    }

    fn render_unlinked_node_binding_screen(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);

        let Some(nid) = self.bound_node_id.clone() else {
            ui.heading("Ningun nivel seleccionado");
            ui.label("Abre la Ventana Visor de Nodos (WorldGraph) y haz clic en cualquier nodo para ver o crear su nivel.");
            if ui.button("Abrir Ventana Visor de Nodos").clicked() {
                self.request_switch_to_world_studio = true;
            }
            return;
        };

        let Some(node) = project.world.nodes.get(&nid).cloned() else {
            return;
        };

        ui.heading(format!(
            "Vinculacion del Nodo: '{}' ({})",
            node.display_name, nid
        ));
        let eff_gp = project
            .world
            .resolve_effective_gameplay_profile(&nid)
            .map(|g| g.0)
            .unwrap_or_else(|| "-".to_string());
        ui.label(format!(
            "Tipo de nodo: {:?}  |  Perfil de juego efectivo: {}",
            node.kind, eff_gp
        ));
        ui.separator();

        if node.kind == NodeKind::Root || node.kind == NodeKind::World || node.kind == NodeKind::Region {
            ui.label(
                "Este nodo actua como contenedor jerarquico (Mundo / Region / Raiz). Selecciona uno de sus niveles hijos en el Visor de Nodos para editar su escenario, o crea un mapa directo si deseas que tenga pantalla jugable.",
            );
        } else {
            ui.label("Este nodo aun no tiene un escenario (LevelDefinition) vinculado. Elige una opcion:");
        }

        ui.add_space(6.0);
        if node.kind != NodeKind::Root
            && ui
                .button(
                    RichText::new(format!(
                        "+ Crear Nuevo Escenario (LevelDefinition) y Vincularlo a '{}'",
                        node.display_name
                    ))
                    .strong()
                    .color(Color32::from_rgb(110, 240, 165)),
                )
                .clicked()
        {
            let mut helper = WorldEditorState::default();
            if let Ok(new_lv_id) = helper.action_create_and_attach_level(&mut project.world, &nid) {
                project.auto_sync_workspace();
                self.open_level(&project.world, new_lv_id);
            }
        }

        let existing_levels: Vec<LevelId> = project.world.levels.keys().cloned().collect();
        if !existing_levels.is_empty() && node.kind != NodeKind::Root {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("O vincular a un nivel existente:");
                egui::ComboBox::from_id_salt("bind_existing_level_combo")
                    .selected_text(if self.attach_existing_level_choice.is_empty() {
                        "(Seleccionar LevelId)"
                    } else {
                        &self.attach_existing_level_choice
                    })
                    .show_ui(ui, |ui| {
                        for lid in &existing_levels {
                            ui.selectable_value(
                                &mut self.attach_existing_level_choice,
                                lid.0.clone(),
                                format!("{} ({})", project.world.levels[lid].display_name, lid),
                            );
                        }
                    });
                if !self.attach_existing_level_choice.is_empty()
                    && ui.button("Vincular Nivel").clicked()
                {
                    let chosen = LevelId::new(self.attach_existing_level_choice.trim());
                    if attach_level(&mut project.world, &nid, chosen.clone()).is_ok() {
                        project.auto_sync_workspace();
                        self.open_level(&project.world, chosen);
                    }
                }
            });
        }
    }

    fn render_spacious_toolbar(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        let Some(active_lv_id) = self.active_level_id.clone() else {
            return;
        };
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);

        ui.horizontal_wrapped(|ui| {
            for (tool, label) in [
                (LevelBrushTool::PaintInstance, "Pintar Celda"),
                (LevelBrushTool::EraseCell, "Borrar"),
                (LevelBrushTool::PaintCollision, "Pintar Colision"),
                (LevelBrushTool::RectSelect, "Seleccionar Region"),
            ] {
                if ui.selectable_label(self.tool == tool, label).clicked() {
                    self.tool = tool;
                }
            }

            ui.separator();
            if ui
                .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Deshacer"))
                .clicked()
                && self.undo(&mut project.world).unwrap_or(false)
            {
                project.auto_sync_workspace();
            }
            if ui
                .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Rehacer"))
                .clicked()
                && self.redo(&mut project.world).unwrap_or(false)
            {
                project.auto_sync_workspace();
            }

            ui.separator();
            if ui.button("Zoom -").clicked() {
                self.zoom_world_camera(0.85);
            }
            ui.label(format!("{:.1}x", self.zoom));
            if ui.button("Zoom +").clicked() {
                self.zoom_world_camera(1.18);
            }

            ui.separator();
            ui.label("Grilla:");
            for snap in [8u16, 16, 32] {
                if ui
                    .selectable_label(self.snap_px == snap, format!("{}px", snap))
                    .clicked()
                {
                    self.set_snap_px(snap);
                }
            }

            if let (Some((x0, y0, x1, y1)), Some(lyr_id)) =
                (self.rect_selection, self.active_layer_id.clone())
            {
                ui.separator();
                if ui.button("Copiar Seleccion").clicked() {
                    let _ = self.copy_rect_region(
                        &project.world,
                        &active_lv_id,
                        &lyr_id,
                        x0,
                        y0,
                        x1,
                        y1,
                    );
                }
            }
            if self.clipboard.is_some() {
                if let (Some((dst_x, dst_y)), Some(lyr_id)) =
                    (self.selected_cell_coords, self.active_layer_id.clone())
                {
                    if ui.button(format!("Pegar en ({},{})", dst_x, dst_y)).clicked()
                        && self
                            .paste_clipboard_region(
                                &mut project.world,
                                &active_lv_id,
                                &lyr_id,
                                dst_x,
                                dst_y,
                            )
                            .is_ok()
                    {
                        project.auto_sync_workspace();
                    }
                }
            }
        });

        if let Some(hd_warn) = self.hd_capability_warning_for_level(&project.world, &active_lv_id) {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(255, 195, 80), hd_warn);
        }
        if let Some(err) = &self.last_diagnostic {
            ui.add_space(4.0);
            ui.colored_label(Color32::from_rgb(255, 115, 115), err);
        }
    }

    fn render_tabbed_right_sidebar(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.sidebar_tab,
                LevelSidebarTab::LayersAndTiles,
                "1. Tiles",
            );
            ui.selectable_value(
                &mut self.sidebar_tab,
                LevelSidebarTab::ObjectsAndScripts,
                "2. Objetos",
            );
            ui.selectable_value(
                &mut self.sidebar_tab,
                LevelSidebarTab::BindingAndSettings,
                "3. Vinculo",
            );
            ui.selectable_value(
                &mut self.sidebar_tab,
                LevelSidebarTab::CellAndAsset8x8,
                "4. 8x8",
            );
        });
        ui.separator();

        match self.sidebar_tab {
            LevelSidebarTab::LayersAndTiles => self.render_tab_layers_and_palettes(ui, project),
            LevelSidebarTab::ObjectsAndScripts => {
                if let Some(active_lv_id) = self.active_level_id.clone() {
                    let bound = self.bound_node_id.clone();
                    self.object_inspector.render_objects_and_scripts_tab(
                        ui,
                        project,
                        &active_lv_id,
                        bound.as_ref(),
                    );
                }
            }
            LevelSidebarTab::BindingAndSettings => {
                self.render_tab_binding_and_settings(ui, project)
            }
            LevelSidebarTab::CellAndAsset8x8 => {
                self.render_tab_asset_vs_instance(ui, project)
            }
        }
    }

    fn render_tab_layers_and_palettes(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        let Some(active_lv_id) = self.active_level_id.clone() else {
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("level_tab_layers_scroll")
            .show(ui, |ui| {
                ui.label(RichText::new("Capas del Nivel").strong());
                if let Some(lv) = project.world.levels.get_mut(&active_lv_id) {
                    for layer in &mut lv.layers {
                        let is_active = self.active_layer_id.as_ref() == Some(&layer.id);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut layer.visible, "");
                            if ui
                                .selectable_label(
                                    is_active,
                                    format!("{} [{:?}]", layer.display_name, layer.kind),
                                )
                                .clicked()
                            {
                                self.active_layer_id = Some(layer.id.clone());
                            }
                            ui.add(
                                egui::DragValue::new(&mut layer.parallax_x)
                                    .speed(0.05)
                                    .range(0.0..=2.0)
                                    .prefix("Px:"),
                            );
                        });
                    }
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_layer_name).desired_width(110.0));
                    if ui.button("+ Capa").clicked() {
                        let nm = self.new_layer_name.clone();
                        let kd = self.new_layer_kind;
                        if self.add_layer(&mut project.world, &active_lv_id, &nm, kd).is_ok() {
                            project.auto_sync_workspace();
                        }
                    }
                });

                ui.separator();
                ui.label(RichText::new("Paleta de Tiles Compartidos").strong());
                let tile_ids: Vec<GraphicAssetId> =
                    project.world.graphic_tiles.keys().cloned().collect();
                for tid in &tile_ids {
                    let tile = &project.world.graphic_tiles[tid];
                    let uses =
                        LevelEditorState::count_instances_of_asset(&project.world, &active_lv_id, tid);
                    let is_brush = self.active_graphic_brush == CellGraphicRef::Tile(tid.clone());

                    ui.horizontal(|ui| {
                        draw_tile_swatch_widget(ui, tile, 22.0);
                        if ui
                            .selectable_label(
                                is_brush,
                                format!("{} ({}) [{}]", tile.display_name, tid, uses),
                            )
                            .clicked()
                        {
                            self.selected_shared_tile = Some(tid.clone());
                            self.active_graphic_brush = CellGraphicRef::Tile(tid.clone());
                            if self.tool == LevelBrushTool::EraseCell {
                                self.tool = LevelBrushTool::PaintInstance;
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_tile_id).desired_width(95.0));
                    ui.add(egui::TextEdit::singleline(&mut self.new_tile_name).desired_width(105.0));
                    if ui.button("+ Tile").clicked() {
                        let t = LevelGraphicTile::new_2bpp(
                            self.new_tile_id.trim(),
                            self.new_tile_name.trim(),
                            [0x3C; 16],
                            0,
                        );
                        if self.register_shared_tile(&mut project.world, t).is_ok() {
                            project.auto_sync_workspace();
                        }
                    }
                });

                ui.separator();
                ui.label(RichText::new("Metatiles 2x2 (No Contiguos)").strong());
                if let Some(lv) = project.world.levels.get(&active_lv_id) {
                    let mts: Vec<_> = lv.metatiles.values().cloned().collect();
                    for mt in mts {
                        let is_mt =
                            self.active_graphic_brush == CellGraphicRef::Metatile(mt.id.clone());
                        if ui
                            .selectable_label(is_mt, format!("{} ({})", mt.display_name, mt.id))
                            .clicked()
                        {
                            self.active_graphic_brush = CellGraphicRef::Metatile(mt.id);
                            self.tool = LevelBrushTool::PaintInstance;
                        }
                    }
                }
                ui.collapsing("Crear Nuevo Metatile 2x2...", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.new_mt_id).desired_width(95.0));
                        ui.add(egui::TextEdit::singleline(&mut self.new_mt_name).desired_width(110.0));
                    });
                    for slot in 0..4 {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{}:", slot));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_mt_slots[slot])
                                    .desired_width(95.0),
                            );
                            ui.checkbox(&mut self.new_mt_flips_h[slot], "FH");
                            ui.checkbox(&mut self.new_mt_flips_v[slot], "FV");
                        });
                    }
                    if ui.button("+ Registrar Metatile").clicked() {
                        let subs: Vec<TileSubRef> = (0..4)
                            .map(|i| TileSubRef {
                                asset_id: GraphicAssetId::new(self.new_mt_slots[i].trim()),
                                flip_h: self.new_mt_flips_h[i],
                                flip_v: self.new_mt_flips_v[i],
                                palette_slot: 0,
                            })
                            .collect();
                        let mt = MetatileDefinition {
                            id: MetatileId::new(self.new_mt_id.trim()),
                            display_name: self.new_mt_name.trim().to_string(),
                            grid_width: 2,
                            grid_height: 2,
                            sub_tiles: subs,
                            default_collision: self.active_collision_brush,
                        };
                        if self
                            .register_explicit_metatile(&mut project.world, &active_lv_id, mt)
                            .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                });

                ui.separator();
                ui.label(RichText::new("Colision al Pintar").strong());
                for col in [
                    CellCollisionKind::Empty,
                    CellCollisionKind::Solid,
                    CellCollisionKind::OneWayUp,
                    CellCollisionKind::Ladder,
                    CellCollisionKind::Hazard,
                    CellCollisionKind::Water,
                    CellCollisionKind::TriggerOnly,
                ] {
                    ui.radio_value(&mut self.active_collision_brush, col, format!("{:?}", col));
                }
            });
    }

    fn render_tab_binding_and_settings(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        let Some(active_lv_id) = self.active_level_id.clone() else {
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("level_tab_binding_scroll")
            .show(ui, |ui| {
                ui.label(RichText::new("Cambiar Nivel Activo").strong());
                let all_levels: Vec<LevelId> = project.world.levels.keys().cloned().collect();
                for lid in &all_levels {
                    let name = &project.world.levels[lid].display_name;
                    if ui
                        .selectable_label(lid == &active_lv_id, format!("{} ({})", name, lid))
                        .clicked()
                    {
                        self.bound_node_id = project
                            .world
                            .nodes
                            .values()
                            .find(|n| n.level_id.as_ref() == Some(lid))
                            .map(|n| n.id.clone());
                        self.open_level(&project.world, lid.clone());
                    }
                }

                ui.separator();
                ui.label(RichText::new("Nodos y Portales Vinculados a este Nivel").strong());
                let owner_nodes: Vec<NodeId> = project
                    .world
                    .nodes
                    .values()
                    .filter(|n| n.level_id.as_ref() == Some(&active_lv_id))
                    .map(|n| n.id.clone())
                    .collect();

                if owner_nodes.is_empty() {
                    ui.weak("Ningun WorldNode apunta aun a este LevelId.");
                } else {
                    for nid in &owner_nodes {
                        let n = &project.world.nodes[nid];
                        ui.colored_label(
                            Color32::from_rgb(120, 230, 175),
                            format!("Nodo dueno: {} ({})", n.display_name, nid),
                        );
                        for tr in project
                            .world
                            .transitions
                            .values()
                            .filter(|t| &t.from_node == nid || &t.to_node == nid)
                        {
                            ui.monospace(format!(
                                "  Portal: {}.{} -> {}.{}",
                                tr.from_node, tr.from_port, tr.to_node, tr.to_spawn
                            ));
                        }
                    }
                }

                ui.separator();
                ui.label(RichText::new("Dimensiones y Vista del Mapa").strong());
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.resize_w_cells)
                            .range(8..=4096)
                            .prefix("Ancho:"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.resize_h_cells)
                            .range(8..=4096)
                            .prefix("Alto:"),
                    );
                    if ui.button("Redimensionar").clicked()
                        && self
                            .resize_level_bounds(
                                &mut project.world,
                                &active_lv_id,
                                self.resize_w_cells,
                                self.resize_h_cells,
                            )
                            .is_ok()
                    {
                        project.auto_sync_workspace();
                    }
                });

                ui.checkbox(&mut self.show_grid, "Mostrar cuadricula");
                ui.checkbox(&mut self.show_collision_overlay, "Mostrar etiquetas de colision");
                ui.checkbox(
                    &mut self.show_nes_viewport_guide,
                    "Mostrar recuadro guia 256x240 (1 pantalla NES)",
                );
                ui.checkbox(
                    &mut self.constrain_classic_8bit_target_preview,
                    "Validar restricciones 8-bit clasico",
                );

                ui.separator();
                if ui.button("Ir a Asset Studio (Gráficos G7)").clicked() {
                    self.request_switch_to_asset_studio = true;
                }
            });
    }

    fn render_tab_asset_vs_instance(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        let Some(active_lv_id) = self.active_level_id.clone() else {
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("level_right_inspector")
            .show(ui, |ui| {
                ui.label(RichText::new("A. Celda Seleccionada (Instancia)").strong());
                if let (Some((cx, cy)), Some(layer_id)) =
                    (self.selected_cell_coords, self.active_layer_id.clone())
                {
                    ui.monospace(format!("Coordenada: ({}, {}) en '{}'", cx, cy, layer_id));
                    let current_cell = project
                        .world
                        .levels
                        .get(&active_lv_id)
                        .and_then(|lv| lv.layers.iter().find(|l| l.id == layer_id))
                        .and_then(|l| l.cells.get(&(cx, cy)))
                        .cloned();

                    if let Some(cell) = current_cell {
                        ui.label(format!("Grafico: {:?}", cell.graphic));
                        ui.label(format!("Colision: {:?}", cell.collision));
                        if let CellGraphicRef::Tile(src_tid) = cell.graphic {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.duplicate_tile_id)
                                    .desired_width(140.0),
                            );
                            if ui.button("Duplicar y Pintar Solo Aqui").clicked() {
                                let new_id = GraphicAssetId::new(self.duplicate_tile_id.trim());
                                if self
                                    .duplicate_shared_tile_and_paint_cell(
                                        &mut project.world,
                                        &active_lv_id,
                                        &layer_id,
                                        cx,
                                        cy,
                                        &src_tid,
                                        new_id,
                                    )
                                    .is_ok()
                                {
                                    project.auto_sync_workspace();
                                }
                            }
                        }
                    } else {
                        ui.weak("Celda vacia.");
                    }
                } else {
                    ui.weak("Haz clic sobre cualquier celda del mapa.");
                }

                ui.separator();
                ui.label(
                    RichText::new("B. Definicion Compartida (Edit Asset 8x8)").strong(),
                );
                let Some(shared_id) = self.selected_shared_tile.clone() else {
                    ui.weak("Selecciona un tile en la pestana '1. Capas y Tiles'.");
                    return;
                };
                let uses = LevelEditorState::count_instances_of_asset(
                    &project.world,
                    &active_lv_id,
                    &shared_id,
                );
                ui.colored_label(
                    Color32::from_rgb(245, 200, 100),
                    format!("'{}' usado en {} celdas de este nivel.", shared_id, uses),
                );

                ui.horizontal(|ui| {
                    for idx in 0..4u8 {
                        if ui
                            .selectable_label(self.paint_color_idx == idx, format!("Color {}", idx))
                            .clicked()
                        {
                            self.paint_color_idx = idx;
                        }
                    }
                });

                if let Some(tile_snapshot) = project.world.graphic_tiles.get(&shared_id).cloned() {
                    let matrix = AutoMemoryMapper::decode_tile_pixels(&tile_snapshot.pixels_2bpp);
                    let cols = tile_palette_colors(tile_snapshot.palette_index);
                    let px_size = 24.0;
                    let (grid_resp, grid_painter) =
                        ui.allocate_painter(Vec2::splat(px_size * 8.0), Sense::click_and_drag());
                    let g_min = grid_resp.rect.min;

                    for r in 0..8 {
                        for c in 0..8 {
                            let r_px = Rect::from_min_size(
                                Pos2::new(
                                    g_min.x + (c as f32) * px_size,
                                    g_min.y + (r as f32) * px_size,
                                ),
                                Vec2::splat(px_size - 1.0),
                            );
                            grid_painter.rect_filled(r_px, 2.0, cols[matrix[r][c] as usize]);
                        }
                    }

                    if grid_resp.clicked() || grid_resp.dragged() {
                        if let Some(pt) = grid_resp.interact_pointer_pos() {
                            let col = ((pt.x - g_min.x) / px_size).floor() as isize;
                            let row = ((pt.y - g_min.y) / px_size).floor() as isize;
                            if (0..8).contains(&row) && (0..8).contains(&col) {
                                let _ = self.edit_shared_tile_pixel(
                                    &mut project.world,
                                    &shared_id,
                                    row as usize,
                                    col as usize,
                                    self.paint_color_idx,
                                );
                            }
                        }
                    }
                    if grid_resp.drag_stopped() {
                        project.auto_sync_workspace();
                    }

                    if let Some(t_mut) = project.world.graphic_tiles.get_mut(&shared_id) {
                        if ui
                            .checkbox(&mut t_mut.is_hd_extended, "Recurso HD Extendido (>8-bit)")
                            .changed()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                }
            });
    }

    fn render_center_map_canvas(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        let Some(active_lv_id) = self.active_level_id.clone() else {
            return;
        };
        let Some(lv_snapshot) = project.world.levels.get(&active_lv_id).cloned() else {
            return;
        };

        let avail = ui.available_rect_before_wrap();
        let (resp, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
        let canvas_rect = resp.rect;

        painter.rect_filled(canvas_rect, 6.0, Color32::from_rgb(16, 19, 26));

        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                self.zoom_world_camera(if scroll > 0.0 { 1.10 } else { 0.90 });
            }
        }

        if resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle)
        {
            let d = resp.drag_delta();
            self.pan_world_camera(d.x, d.y);
        }

        let cw = (lv_snapshot.bounds.cell_width_px as f32) * self.zoom;
        let ch = (lv_snapshot.bounds.cell_height_px as f32) * self.zoom;
        let origin = Pos2::new(
            canvas_rect.min.x + self.camera_pan_x,
            canvas_rect.min.y + self.camera_pan_y,
        );
        let map_rect = Rect::from_min_size(
            origin,
            Vec2::new(
                (lv_snapshot.bounds.width_cells as f32) * cw,
                (lv_snapshot.bounds.height_cells as f32) * ch,
            ),
        );

        painter.rect_filled(
            map_rect.intersect(canvas_rect),
            0.0,
            Color32::from_rgb(26, 31, 44),
        );

        let mut sorted_layers = lv_snapshot.layers.clone();
        sorted_layers.sort_by_key(|l| l.z_order);

        for layer in &sorted_layers {
            if !layer.visible {
                continue;
            }
            for (&(cx, cy), cell) in &layer.cells {
                let cell_min = Pos2::new(origin.x + (cx as f32) * cw, origin.y + (cy as f32) * ch);
                let cell_rect = Rect::from_min_size(cell_min, Vec2::new(cw, ch));
                if !canvas_rect.intersects(cell_rect) {
                    continue;
                }

                match &cell.graphic {
                    CellGraphicRef::Empty => {}
                    CellGraphicRef::Tile(tid) => {
                        if let Some(tile) = project.world.graphic_tiles.get(tid) {
                            paint_2bpp_tile_in_rect(&painter, cell_rect, tile, false, false);
                        }
                    }
                    CellGraphicRef::Metatile(mt_id) => {
                        if let Some(mt) = lv_snapshot.metatiles.get(mt_id) {
                            let sub_w = cw / (mt.grid_width.max(1) as f32);
                            let sub_h = ch / (mt.grid_height.max(1) as f32);
                            for (idx, sub) in mt.sub_tiles.iter().enumerate() {
                                let sx = (idx % usize::from(mt.grid_width.max(1))) as f32;
                                let sy = (idx / usize::from(mt.grid_width.max(1))) as f32;
                                let sub_rect = Rect::from_min_size(
                                    Pos2::new(cell_min.x + sx * sub_w, cell_min.y + sy * sub_h),
                                    Vec2::new(sub_w, sub_h),
                                );
                                if let Some(tile) = project.world.graphic_tiles.get(&sub.asset_id) {
                                    paint_2bpp_tile_in_rect(
                                        &painter,
                                        sub_rect,
                                        tile,
                                        sub.flip_h,
                                        sub.flip_v,
                                    );
                                }
                            }
                        }
                    }
                }

                if self.show_collision_overlay {
                    if let Some((col_fill, badge)) = collision_color(cell.collision) {
                        painter.rect_filled(cell_rect, 0.0, col_fill);
                        if cw >= 14.0 {
                            painter.text(
                                cell_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                badge,
                                egui::FontId::monospace((cw * 0.45).clamp(8.0, 14.0)),
                                Color32::WHITE,
                            );
                        }
                    }
                }
            }
        }

        if self.show_grid && cw >= 6.0 {
            let cells_per_snap_x =
                (self.snap_px / lv_snapshot.bounds.cell_width_px.max(1)).max(1);
            let cells_per_snap_y =
                (self.snap_px / lv_snapshot.bounds.cell_height_px.max(1)).max(1);
            let grid_stroke = Stroke::new(0.6, Color32::from_rgba_unmultiplied(90, 105, 130, 75));

            let mut x = 0u32;
            while x <= lv_snapshot.bounds.width_cells {
                let px = origin.x + (x as f32) * cw;
                if px >= canvas_rect.min.x && px <= canvas_rect.max.x {
                    painter.line_segment(
                        [
                            Pos2::new(px, map_rect.min.y.max(canvas_rect.min.y)),
                            Pos2::new(px, map_rect.max.y.min(canvas_rect.max.y)),
                        ],
                        grid_stroke,
                    );
                }
                x += u32::from(cells_per_snap_x);
            }
            let mut y = 0u32;
            while y <= lv_snapshot.bounds.height_cells {
                let py = origin.y + (y as f32) * ch;
                if py >= canvas_rect.min.y && py <= canvas_rect.max.y {
                    painter.line_segment(
                        [
                            Pos2::new(map_rect.min.x.max(canvas_rect.min.x), py),
                            Pos2::new(map_rect.max.x.min(canvas_rect.max.x), py),
                        ],
                        grid_stroke,
                    );
                }
                y += u32::from(cells_per_snap_y);
            }
        }

        for sp in lv_snapshot.spawns.values() {
            let sp_pt = Pos2::new(
                origin.x + sp.x_px * self.zoom,
                origin.y + sp.y_px * self.zoom,
            );
            if canvas_rect.contains(sp_pt) {
                painter.circle_filled(sp_pt, 5.5, Color32::from_rgb(80, 245, 150));
                painter.text(
                    sp_pt + Vec2::new(7.0, -6.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("Spawn: {}", sp.id),
                    egui::FontId::proportional(11.5),
                    Color32::from_rgb(120, 255, 175),
                );
            }
        }
        for obj in lv_snapshot.objects.values() {
            let obj_rect = Rect::from_min_size(
                Pos2::new(
                    origin.x + obj.transform.x * self.zoom,
                    origin.y + obj.transform.y * self.zoom,
                ),
                Vec2::new(
                    obj.transform.width * self.zoom,
                    obj.transform.height * self.zoom,
                ),
            );
            if canvas_rect.intersects(obj_rect) {
                let is_sel = self.object_inspector.selected_object_id.as_ref() == Some(&obj.id);
                let col = if is_sel {
                    Color32::from_rgb(120, 235, 255)
                } else {
                    Color32::from_rgb(255, 215, 90)
                };
                painter.rect_stroke(obj_rect, 2.0, Stroke::new(if is_sel { 2.4 } else { 1.8 }, col));
                painter.text(
                    obj_rect.min + Vec2::new(0.0, -3.0),
                    egui::Align2::LEFT_BOTTOM,
                    &obj.display_name,
                    egui::FontId::proportional(11.0),
                    col,
                );
            }
        }

        if self.show_nes_viewport_guide {
            let nes_guide = Rect::from_min_size(
                origin,
                Vec2::new(256.0 * self.zoom, 240.0 * self.zoom),
            );
            painter.rect_stroke(
                nes_guide.intersect(canvas_rect),
                0.0,
                Stroke::new(1.3, Color32::from_rgba_unmultiplied(110, 210, 255, 140)),
            );
        }

        if let Some((x0, y0, x1, y1)) = self.rect_selection {
            let sel_r = Rect::from_min_max(
                Pos2::new(origin.x + (x0 as f32) * cw, origin.y + (y0 as f32) * ch),
                Pos2::new(
                    origin.x + ((x1 + 1) as f32) * cw,
                    origin.y + ((y1 + 1) as f32) * ch,
                ),
            );
            painter.rect_stroke(sel_r, 0.0, Stroke::new(2.0, Color32::YELLOW));
        }

        painter.rect_stroke(
            map_rect.intersect(canvas_rect),
            0.0,
            Stroke::new(1.5, Color32::from_rgb(140, 155, 185)),
        );

        if (resp.clicked() || resp.dragged_by(egui::PointerButton::Primary))
            && self.tool != LevelBrushTool::EditSharedAsset
        {
            if let Some(pos) = resp.interact_pointer_pos() {
                let rel_x = (pos.x - origin.x) / cw;
                let rel_y = (pos.y - origin.y) / ch;
                if rel_x >= 0.0 && rel_y >= 0.0 {
                    let cx = rel_x.floor() as u32;
                    let cy = rel_y.floor() as u32;
                    if cx < lv_snapshot.bounds.width_cells && cy < lv_snapshot.bounds.height_cells {
                        self.selected_cell_coords = Some((cx, cy));
                        if let Some(layer_id) = self.active_layer_id.clone() {
                            match self.tool {
                                LevelBrushTool::PaintInstance => {
                                    let cell = MapCell {
                                        graphic: self.active_graphic_brush.clone(),
                                        collision: self.active_collision_brush,
                                    };
                                    let _ = self.paint_cell_instance(
                                        &mut project.world,
                                        &active_lv_id,
                                        &layer_id,
                                        cx,
                                        cy,
                                        cell,
                                    );
                                }
                                LevelBrushTool::EraseCell => {
                                    let _ = self.erase_cell_instance(
                                        &mut project.world,
                                        &active_lv_id,
                                        &layer_id,
                                        cx,
                                        cy,
                                    );
                                }
                                LevelBrushTool::PaintCollision => {
                                    let col = self.active_collision_brush;
                                    let _ = self.paint_collision_only(
                                        &mut project.world,
                                        &active_lv_id,
                                        &layer_id,
                                        cx,
                                        cy,
                                        col,
                                    );
                                }
                                LevelBrushTool::RectSelect => {
                                    let anchor = *self.rect_drag_anchor.get_or_insert((cx, cy));
                                    self.rect_selection = Some((
                                        anchor.0.min(cx),
                                        anchor.1.min(cy),
                                        anchor.0.max(cx),
                                        anchor.1.max(cy),
                                    ));
                                }
                                LevelBrushTool::EditSharedAsset => {}
                            }
                        }
                    }
                }
            }
        }
        if resp.drag_stopped() {
            self.rect_drag_anchor = None;
            project.auto_sync_workspace();
        }
    }
}

fn draw_tile_swatch_widget(ui: &mut egui::Ui, tile: &LevelGraphicTile, size: f32) {
    let (resp, painter) = ui.allocate_painter(Vec2::splat(size), Sense::hover());
    paint_2bpp_tile_in_rect(&painter, resp.rect, tile, false, false);
}

fn paint_2bpp_tile_in_rect(
    painter: &egui::Painter,
    rect: Rect,
    tile: &LevelGraphicTile,
    flip_h: bool,
    flip_v: bool,
) {
    let cols = tile_palette_colors(tile.palette_index);
    if rect.width() < 8.0 || rect.height() < 8.0 {
        painter.rect_filled(rect, 0.0, cols[2]);
        return;
    }
    let matrix = AutoMemoryMapper::decode_tile_pixels(&tile.pixels_2bpp);
    let pw = rect.width() / 8.0;
    let ph = rect.height() / 8.0;
    for r in 0..8 {
        let src_r = if flip_v { 7 - r } else { r };
        for c in 0..8 {
            let src_c = if flip_h { 7 - c } else { c };
            let cidx = matrix[src_r][src_c] as usize;
            let pr = Rect::from_min_size(
                Pos2::new(rect.min.x + (c as f32) * pw, rect.min.y + (r as f32) * ph),
                Vec2::new(pw.ceil(), ph.ceil()),
            );
            painter.rect_filled(pr, 0.0, cols[cidx]);
        }
    }
}
