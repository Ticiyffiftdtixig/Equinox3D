//! Blender-inspired editor layout and panels.
use crate::mesh::{Mesh, SelMode};
use crate::modifiers::{ModKind, Modifier};
use crate::viewport::Action;
use crate::{App, GizmoMode, InputMode, Mode, PropTab, ShaderKind, Shading, UiMode, Workspace};
use eframe::egui::{self, Align, Color32, Layout};

impl App {
    pub fn panels(&mut self, ctx: &egui::Context) {
        // Window launchers are processed one frame after their menu/button click.
        // This avoids egui treating the launch click as input to the newly created window.
        if self.pending_preferences_open {
            self.show_prefs = true;
            self.pending_preferences_open = false;
        }
        if self.pending_documentation_open {
            self.show_docs = true;
            self.pending_documentation_open = false;
        }
        self.apply_editor_appearance(ctx);
        self.menu_bar(ctx);

        egui::TopBottomPanel::bottom("status_bar")
            .resizable(false)
            .exact_height(24.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(if self.mode == Mode::Object { "Object Mode" } else { "Edit Mode" });
                    ui.separator();
                    if let Some(i) = self.active.filter(|&i| i < self.objs.len()) {
                        let obj = &self.objs[i];
                        ui.label(format!("{}  |  {} vertices  |  {} faces  |  {} triangles", obj.name, obj.mesh.verts.len(), obj.mesh.faces.len(), obj.mesh.tri_count()));
                    } else if let Some(index) = self.selected_light {
                        if let Some(light) = self.lights.get(index) { ui.label(format!("{} · {} Light", light.name, light.kind.name())); }
                    } else if self.camera_selected {
                        ui.label(format!("{} · Scene Camera", self.scene_camera.name));
                    } else {
                        ui.label("No active object");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(&self.status);
                        ui.separator();
                        ui.label(if self.settings.low_end { "Low-end mode" } else { "Performance: balanced" });
                    });
                });
            });

        if self.settings.show_tool_shelf {
            if self.workspace == Workspace::Viewport {
                let response = egui::SidePanel::left(egui::Id::new(("tool_shelf", self.settings.panel_layout_generation)))
                    .resizable(true)
                    .default_width(self.settings.tool_shelf_width.clamp(112.0, 220.0))
                    .min_width(112.0)
                    .max_width(260.0)
                    .show(ctx, |ui| self.tool_shelf(ui));
                self.settings.tool_shelf_width = response.response.rect.width().clamp(112.0, 260.0);
            } else {
                let workspace_id = match self.workspace {
                    Workspace::Shading => "shading_tools",
                    Workspace::Texture => "texture_tools",
                    Workspace::Rendering => "render_tools",
                    Workspace::Baking => "baking_tools",
                    Workspace::Scripting => "scripting_tools",
                    Workspace::Viewport => "tool_shelf",
                };
                egui::SidePanel::left(egui::Id::new((workspace_id, self.settings.panel_layout_generation)))
                    .resizable(true).default_width(220.0).min_width(190.0).max_width(320.0)
                    .show(ctx, |ui| self.workspace_sidebar(ui));
            }
        }

        // The right dock is independent from the left workspace shelf in every workspace.
        if self.settings.show_properties {
            let response = egui::SidePanel::right(egui::Id::new(("properties", self.settings.panel_layout_generation)))
                .resizable(true)
                .default_width(self.settings.properties_width.clamp(270.0, 480.0))
                .min_width(250.0)
                .max_width(520.0)
                .show(ctx, |ui| {
                    if self.workspace == Workspace::Viewport { self.properties(ui); }
                    else { self.workspace_inspector(ui); }
                });
            self.settings.properties_width = response.response.rect.width().clamp(250.0, 520.0);
        }

        egui::CentralPanel::default().show(ctx, |ui| self.viewport_ui(ui));

        self.preferences_window(ctx);
        self.add_window(ctx);
        self.file_window(ctx);
        self.first_run_window(ctx);
        self.rename_window(ctx);
        self.uv_mapping_window(ctx);
        self.documentation_window(ctx);
    }

    pub(crate) fn request_preferences(&mut self, ctx: &egui::Context) {
        self.pending_preferences_open = true;
        ctx.request_repaint();
    }

    pub(crate) fn request_documentation(&mut self, ctx: &egui::Context, tab: Option<usize>) {
        if let Some(tab) = tab { self.docs_tab = tab; }
        self.pending_documentation_open = true;
        ctx.request_repaint();
    }

    fn menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("main_menu").resizable(false).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button(self.tr("File", "Файл", "Archivo", "Datei"), |ui| {
                    if ui.button("Import Model…").clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("3D models", &["obj", "stl", "ply", "gltf", "glb"]).pick_file() {
                            self.file_msg = match self.import_model(&path.to_string_lossy()) { Ok(()) => format!("Imported {}", path.file_name().and_then(|n| n.to_str()).unwrap_or("model")), Err(e) => format!("Import failed: {e}") };
                            self.show_file = true;
                        }
                        ui.close_menu();
                    }
                    ui.menu_button("Export Model…", |ui| {
                        for (label, extension, filter) in [
                            ("glTF 2.0 (.gltf)", "gltf", "glTF JSON"),
                            ("Binary glTF (.glb)", "glb", "glTF Binary"),
                            ("Wavefront OBJ (.obj)", "obj", "Wavefront OBJ"),
                            ("STL mesh (.stl)", "stl", "STL mesh"),
                            ("PLY mesh (.ply)", "ply", "PLY mesh"),
                        ] {
                            if ui.button(label).clicked() {
                                self.export_with_dialog(extension, filter);
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Preferences…").clicked() {
                        self.request_preferences(ctx);
                        ui.close_menu();
                    }
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button(self.tr("Edit", "Правка", "Editar", "Bearbeiten"), |ui| {
                    if ui.button("Undo  Ctrl+Z").clicked() { self.pending.push(Action::Undo); ui.close_menu(); }
                    if ui.button("Redo  Ctrl+Shift+Z").clicked() { self.pending.push(Action::Redo); ui.close_menu(); }
                    ui.separator();
                    if ui.button("Preferences…").clicked() { self.request_preferences(ctx); ui.close_menu(); }
                });
                ui.menu_button(self.tr("Add", "Добавить", "Añadir", "Hinzufügen"), |ui| {
                    self.add_menu_item(ui, "Cube", Mesh::cube());
                    self.add_menu_item(ui, "Plane", Mesh::plane());
                    self.add_menu_item(ui, "UV Sphere", Mesh::uv_sphere(24, 12));
                    self.add_menu_item(ui, "Cylinder", Mesh::cylinder(24));
                    self.add_menu_item(ui, "Cone", Mesh::cone(24));
                    self.add_menu_item(ui, "Torus", Mesh::torus(24, 12));
                    ui.separator();
                    ui.menu_button("Light", |ui| {
                        if ui.button("Point Light").clicked() { self.add_light("Point Light", glam::Vec3::new(2.0, 2.0, 3.0), [1.0, 0.86, 0.68], 3.0, 8.0); ui.close_menu(); }
                        if ui.button("Spot Light").clicked() { self.add_light_kind(crate::LightKind::Spot, "Spot Light", glam::Vec3::new(2.0, -2.0, 3.0), [1.0, 0.92, 0.78], 4.0, 12.0); ui.close_menu(); }
                        if ui.button("Area Light").clicked() { self.add_light_kind(crate::LightKind::Area, "Area Light", glam::Vec3::new(0.0, -3.0, 4.0), [1.0, 0.92, 0.82], 5.0, 12.0); ui.close_menu(); }
                        if ui.button("Sun (Directional)").clicked() { self.add_light_kind(crate::LightKind::Sun, "Sun", glam::Vec3::new(0.0, 0.0, 4.0), [1.0, 1.0, 0.92], 1.5, 0.0); ui.close_menu(); }
                    });
                    if ui.button("Camera").clicked() { self.add_scene_camera(); ui.close_menu(); }
                    ui.menu_button("Material Color", |ui| {
                        let palette = [("Neutral", [0.72,0.74,0.76]), ("Warm", [0.82,0.56,0.34]), ("Red", [0.78,0.20,0.22]), ("Yellow", [0.88,0.70,0.22]), ("Green", [0.22,0.58,0.36]), ("Blue", [0.20,0.40,0.78]), ("Violet", [0.52,0.32,0.72])];
                        for (name, rgb) in palette { if ui.button(name).clicked() { if let Some(i) = self.active { self.push_undo(); self.objs[i].color = rgb; self.objs[i].touch(); } ui.close_menu(); } }
                    });
                });
                ui.menu_button(self.tr("Mesh", "Сетка", "Malla", "Netz"), |ui| {
                    for (name, action) in [
                        ("Extrude", Action::Extrude), ("Inset Faces", Action::Inset),
                        ("Loop Cut", Action::LoopCut), ("Knife", Action::Knife),
                        ("Fill", Action::Fill), ("Merge at Center", Action::MergeCenter),
                        ("Merge by Distance", Action::MergeDist), ("Delete", Action::Delete),
                        ("Triangulate", Action::Triangulate), ("Recalculate Normals", Action::Recalc),
                    ] {
                        if ui.button(name).clicked() { self.pending.push(action); ui.close_menu(); }
                    }
                });
                ui.menu_button(self.tr("View", "Вид", "Vista", "Ansicht"), |ui| {
                    for (name, action) in [
                        ("Frame All", Action::FrameAll), ("Frame Selected", Action::FrameSel),
                        ("Front", Action::ViewFront), ("Back", Action::ViewBack),
                        ("Right", Action::ViewRight), ("Left", Action::ViewLeft),
                        ("Top", Action::ViewTop), ("Bottom", Action::ViewBottom),
                        ("Toggle Orthographic", Action::ToggleOrtho),
                    ] {
                        if ui.button(name).clicked() { self.pending.push(action); ui.close_menu(); }
                    }
                    ui.separator();
                    ui.checkbox(&mut self.settings.show_tool_shelf, "Show Tool Shelf");
                    ui.checkbox(&mut self.settings.show_properties, "Show Right Properties Panel");
                });
                ui.menu_button(self.tr("Extensions", "Расширения", "Extensiones", "Erweiterungen"), |ui| {
                    if ui.button("Create Add-on…").clicked() { self.create_addon_dialog(); ui.close_menu(); }
                    if ui.button("Open Add-ons Folder").clicked() { Self::open_addon_folder(); ui.close_menu(); }
                    if ui.button("MCP Server Documentation").clicked() { self.request_documentation(ctx, Some(4)); ui.close_menu(); }
                    ui.separator();
                    let addons = Self::discover_addons();
                    if addons.is_empty() {
                        ui.label("No .eqx add-ons found");
                    } else {
                        for path in addons {
                            let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Unnamed add-on").to_string();
                            if ui.button(title).clicked() {
                                match std::fs::read_to_string(&path) {
                                    Ok(source) => self.run_script_source(&source, "add-on"),
                                    Err(e) => self.script_output = format!("Could not read add-on: {e}"),
                                }
                                ui.close_menu();
                            }
                        }
                    }
                });
                ui.menu_button(self.tr("Help", "Справка", "Ayuda", "Hilfe"), |ui| {
                    ui.label("Equinox 0.1.0 — polygon modeling editor");
                    ui.label("Tab: Object/Edit · G/R/S: transforms");
                    ui.label("E: Extrude · Ctrl+R: Loop Cut · K: Knife");
                    ui.label("U: UV tools · Shift+A: Add menu");
                    if ui.button("Open Documentation…").clicked() { self.request_documentation(ctx, None); ui.close_menu(); }
                });
                ui.separator();
                let brand = self.settings.custom_accent;
                ui.label(egui::RichText::new("EQUINOX").strong().color(Color32::from_rgb(brand[0], brand[1], brand[2])));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("⚙ Preferences").on_hover_text("Application preferences").clicked() { self.request_preferences(ctx); }
                    if ui.add(egui::Button::new(egui::RichText::new("▤  DOCUMENTATION").strong()).fill(Color32::from_rgb(52, 105, 149))).on_hover_text("Open the Equinox user manual, coding guide, add-on guide and MCP guide").clicked() { self.request_documentation(ctx, None); }
                });
            });
        });
    }

    fn export_with_dialog(&mut self, extension: &str, filter_name: &str) {
        let suggested_name = format!("equinox_scene.{extension}");
        if let Some(mut path) = rfd::FileDialog::new()
            .set_file_name(&suggested_name)
            .add_filter(filter_name, &[extension])
            .save_file()
        {
            // Some native dialogs may return a path without the selected extension.
            if path.extension().is_none() { path.set_extension(extension); }
            self.file_msg = match self.export_model(&path.to_string_lossy()) {
                Ok(()) => format!("Exported {}", path.display()),
                Err(error) => format!("Export failed: {error}"),
            };
            self.show_file = true;
        }
    }

    fn add_menu_item(&mut self, ui: &mut egui::Ui, name: &'static str, mesh: Mesh) {
        if ui.button(name).clicked() {
            self.push_undo();
            self.add_object(name, mesh);
            ui.close_menu();
        }
    }

    fn scene_outliner(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("SCENE / OUTLINER").default_open(true).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                let object_rows: Vec<(usize, String, bool)> = self.objs.iter().enumerate().map(|(i, o)| (i, o.name.clone(), o.selected)).collect();
                for (index, name, selected) in object_rows {
                    if ui.selectable_label(selected, format!("◈  {name}")).clicked() {
                        self.active = Some(index);
                        self.selected_light = None;
                        self.camera_selected = false;
                        for (i, object) in self.objs.iter_mut().enumerate() { object.selected = i == index; }
                        self.mode = Mode::Object;
                        self.tab = PropTab::Object;
                    }
                }
                if !self.lights.is_empty() { ui.separator(); }
                let light_rows: Vec<(usize, String, bool, &'static str)> = self.lights.iter().enumerate().map(|(i, l)| (i, l.name.clone(), self.selected_light == Some(i), match l.kind { crate::LightKind::Point => "●", crate::LightKind::Sun => "☼", crate::LightKind::Spot => "◉", crate::LightKind::Area => "▣" })).collect();
                for (index, name, selected, glyph) in light_rows {
                    if ui.selectable_label(selected, format!("{glyph}  {name}")).clicked() { self.select_light(index); }
                }
                ui.horizontal(|ui| {
                    let mut visible = self.scene_camera.visible;
                    if ui.checkbox(&mut visible, "").on_hover_text("Show / hide scene camera").changed() { self.scene_camera.visible = visible; }
                    if ui.selectable_label(self.camera_selected, format!("▱  {}", self.scene_camera.name)).clicked() { self.select_scene_camera(); }
                });
            });
        });
        ui.separator();
    }

    fn workspace_inspector(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some(index) = self.selected_light {
                self.light_properties(ui, index);
                ui.separator();
            } else if self.camera_selected {
                self.camera_properties(ui);
                ui.separator();
            } else if self.active.is_some() {
                self.object_properties(ui);
                ui.separator();
            }
            ui.heading("WORKSPACE SETTINGS");
            self.workspace_settings(ui);
        });
    }

    fn workspace_settings(&mut self, ui: &mut egui::Ui) {
        match self.workspace {
            Workspace::Shading => {
                ui.heading("MATERIAL INSPECTOR");
                ui.label("Viewport and material preview");
                ui.separator();
                ui.label("Display mode");
                ui.selectable_value(&mut self.view.shading, Shading::Wire, "Wireframe");
                ui.selectable_value(&mut self.view.shading, Shading::Solid, "Solid");
                ui.selectable_value(&mut self.view.shading, Shading::Textured, "Material Preview");
                ui.checkbox(&mut self.view.ground_shadows, "Ground shadow preview");
                ui.add(egui::Slider::new(&mut self.view.shadow_strength, 0.0..=1.0).text("Shadow strength"));
                ui.separator();
                ui.label("Shader model");
                egui::ComboBox::from_id_salt("right_shading_shader").selected_text(self.view.shader.name()).show_ui(ui, |ui| { for shader in ShaderKind::ALL { ui.selectable_value(&mut self.view.shader, shader, shader.name()); } });
                if let Some(index) = self.active {
                    if let Some(object) = self.objs.get_mut(index) {
                        ui.separator();
                        ui.label("Base Color");
                        let mut color = Color32::from_rgb((object.color[0]*255.0) as u8, (object.color[1]*255.0) as u8, (object.color[2]*255.0) as u8);
                        if egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed() { object.color = [color.r() as f32/255.0, color.g() as f32/255.0, color.b() as f32/255.0]; object.touch(); }
                        ui.checkbox(&mut object.smooth, "Smooth shading");
                        ui.checkbox(&mut object.visible, "Visible in preview");
                    }
                } else { ui.weak("Select a mesh object in the Scene list to edit its base color."); }
                ui.separator();
                ui.label(format!("Texture: {}", if self.texture_path.is_empty() { "No image loaded" } else { self.texture_path.as_str() }));
                if ui.button("Load Image Texture…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() { self.texture_status = match self.load_texture_file(&path.to_string_lossy()) { Ok(()) => self.texture_status.clone(), Err(e) => e }; }
                }
            }
            Workspace::Texture => {
                ui.heading("IMAGE / UV INSPECTOR");
                ui.separator();
                ui.label("Active image");
                ui.label(if self.texture_path.is_empty() { "No image loaded" } else { self.texture_path.as_str() });
                if ui.button("Load PNG / JPEG…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() { self.texture_status = match self.load_texture_file(&path.to_string_lossy()) { Ok(()) => self.texture_status.clone(), Err(e) => e }; }
                }
                if !self.texture_status.is_empty() { ui.weak(&self.texture_status); }
                ui.separator();
                ui.label("UV projection");
                egui::ComboBox::from_id_salt("right_texture_mapping").selected_text(self.texture_mapping.name()).show_ui(ui, |ui| { for map in crate::mesh::TextureMapping::ALL { ui.selectable_value(&mut self.texture_mapping, map, map.name()); } });
                if let Some(index) = self.active { if let Some(object) = self.objs.get(index) { ui.label(format!("{} UV face groups", object.uv_offsets.len())); } }
                ui.weak("Texture painting and a full UV island packer are not included yet.");
            }
            Workspace::Rendering => {
                ui.heading("RENDER / OUTPUT");
                ui.separator();
                ui.checkbox(&mut self.view.ground_shadows, "Ground shadow preview");
                ui.add(egui::Slider::new(&mut self.view.shadow_strength, 0.0..=1.0).text("Shadow strength"));
                ui.weak("This preview projects shadows onto the world Z=0 ground plane. It is not a full shadow-map system and does not create mesh-to-mesh shadows.");
                ui.separator();
                ui.checkbox(&mut self.scene_camera.visible, "Show scene camera gizmo");
                ui.checkbox(&mut self.scene_camera.active, "Active scene camera");
                ui.label("Camera lens");
                ui.add(egui::Slider::new(&mut self.scene_camera.lens_mm, 12.0..=200.0).text("Focal length (mm)"));
                ui.label("Output preview");
                ui.horizontal(|ui| { ui.label("Resolution"); ui.label("1920 × 1080 preview"); });
                ui.weak("Cinematic remains a real-time raster preview, not an offline path tracer.");
            }
            Workspace::Baking => {
                ui.heading("BAKE INSPECTOR");
                ui.label("Current bake writes base color with optional diffuse shading.");
                ui.label("Cast shadows and ambient occlusion are not included in the texture bake.");
                ui.separator();
                ui.checkbox(&mut self.bake_with_lighting, "Simple diffuse contribution");
            }
            Workspace::Scripting => {
                ui.heading("SCRIPT INSPECTOR");
                ui.separator();
                ui.label("Equinox Script · .eqx");
                ui.weak("Scripts operate on scene objects through the restricted command language. They do not have shell, network or unrestricted file access.");
                if ui.button("Open Coding Guide").clicked() { self.request_documentation(ui.ctx(), Some(2)); }
            }
            Workspace::Viewport => {}
        }
    }

    fn tool_shelf(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            self.scene_outliner(ui);
            ui.add_space(6.0);
            ui.label(egui::RichText::new("TOOLS").small().strong());
            ui.separator();
            let w = ui.available_width();
            if ui.add_sized([w, 32.0], egui::Button::new("Select All")).on_hover_text("Select all geometry — A; click in the viewport to select individual elements").clicked() {
                self.pending.push(Action::SelectAll);
            }
            for (label, mode, tip) in [
                ("Move", GizmoMode::Move, "Move gizmo — G starts Grab; X/Y/Z constrain axes"),
                ("Rotate", GizmoMode::Rotate, "Rotate gizmo — R starts Rotate; X/Y/Z constrain axes"),
                ("Scale", GizmoMode::Scale, "Scale gizmo — S starts Scale; center handle scales uniformly"),
            ] {
                if ui.add_sized([w, 32.0], egui::SelectableLabel::new(self.gizmo_mode == mode, label)).on_hover_text(tip).clicked() {
                    self.gizmo_mode = mode;
                }
            }
            ui.separator();
            for (label, action, tip) in [
                ("Extrude", Action::Extrude, "Extrude selected faces/edges — E"),
                ("Inset", Action::Inset, "Inset selected faces — I"),
                ("Loop Cut", Action::LoopCut, "Loop Cut — Ctrl+R"),
                ("Knife", Action::Knife, "Knife tool — K"),
                ("Delete", Action::Delete, "Delete selected geometry — X"),
            ] {
                if ui.add_sized([w, 32.0], egui::Button::new(label)).on_hover_text(tip).clicked() {
                    self.pending.push(action);
                }
            }
            ui.separator();
            if ui.add_sized([w, 30.0], egui::Button::new("Add Mesh")).on_hover_text("Add a cube, plane, sphere or another primitive").clicked() {
                self.add_menu = Some(egui::pos2(ui.min_rect().right() + 8.0, ui.min_rect().top() + 90.0));
            }
            if ui.add_sized([w, 30.0], egui::Button::new("Frame Selected")).on_hover_text("Frame selected geometry — NumPad .").clicked() {
                self.pending.push(Action::FrameSel);
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new("NAVIGATION").small().strong());
            let input_label = if self.settings.input == InputMode::Mouse { "Mouse" } else { "Touchpad" };
            if ui.add_sized([w, 30.0], egui::Button::new(input_label)).on_hover_text("Switch between mouse and touchpad navigation").clicked() {
                self.settings.input = if self.settings.input == InputMode::Mouse { InputMode::Touchpad } else { InputMode::Mouse };
                self.settings.first_run = false;
            }
        });
    }

    pub(crate) fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("EQUINOX").strong());
            ui.separator();
            for (workspace, label) in [
                (Workspace::Viewport, self.tr("Viewport", "Вид", "Vista", "Ansicht")),
                (Workspace::Shading, self.tr("Shading", "Материалы", "Sombreado", "Shading")),
                (Workspace::Texture, self.tr("Texture", "Текстуры", "Texturas", "Texturen")),
                (Workspace::Rendering, self.tr("Rendering", "Рендер", "Renderizado", "Rendering")),
                (Workspace::Baking, self.tr("Baking", "Запекание", "Horneado", "Backen")),
                (Workspace::Scripting, self.tr("Coding", "Кодинг", "Código", "Scripting")),
            ] {
                if ui.selectable_label(self.workspace == workspace, label).clicked() {
                    self.workspace = workspace;
                    if workspace == Workspace::Texture { self.view.shading = Shading::Textured; }
                    if workspace == Workspace::Rendering { self.view.shader = ShaderKind::Cinematic; self.view.shading = Shading::Textured; }
                }
            }
            ui.separator();
            if matches!(self.workspace, Workspace::Viewport | Workspace::Shading | Workspace::Rendering | Workspace::Baking) {
                if ui.selectable_label(self.mode == Mode::Object, "Object").clicked() { self.set_mode(Mode::Object); }
                if ui.selectable_label(self.mode == Mode::Edit, "Edit").clicked() { self.set_mode(Mode::Edit); }
                if self.mode == Mode::Edit {
                    ui.separator();
                    if ui.selectable_label(self.sel_mode == SelMode::Vert, "Vertex [1]").clicked() { self.set_sel_mode(SelMode::Vert); }
                    if ui.selectable_label(self.sel_mode == SelMode::Edge, "Edge [2]").clicked() { self.set_sel_mode(SelMode::Edge); }
                    if ui.selectable_label(self.sel_mode == SelMode::Face, "Face [3]").clicked() { self.set_sel_mode(SelMode::Face); }
                }
                ui.separator();
                ui.label("Gizmo:");
                if ui.selectable_label(self.gizmo_mode == GizmoMode::Move, "Move").on_hover_text("Move (G)").clicked() { self.gizmo_mode = GizmoMode::Move; }
                if ui.selectable_label(self.gizmo_mode == GizmoMode::Rotate, "Rotate").on_hover_text("Rotate (R)").clicked() { self.gizmo_mode = GizmoMode::Rotate; }
                if ui.selectable_label(self.gizmo_mode == GizmoMode::Scale, "Scale").on_hover_text("Scale (S)").clicked() { self.gizmo_mode = GizmoMode::Scale; }
                ui.separator();
                ui.label("Shading:");
                ui.selectable_value(&mut self.view.shading, Shading::Wire, "Wire");
                ui.selectable_value(&mut self.view.shading, Shading::Solid, "Solid");
                ui.selectable_value(&mut self.view.shading, Shading::Textured, "Material");
                egui::ComboBox::from_id_salt("viewport_shader").selected_text(self.view.shader.name()).width(96.0).show_ui(ui, |ui| {
                    for shader in ShaderKind::ALL { ui.selectable_value(&mut self.view.shader, shader, shader.name()); }
                });
            } else if self.workspace == Workspace::Texture {
                ui.label("UV Mapping Workspace");
                egui::ComboBox::from_id_salt("uv_mapping_header").selected_text(self.texture_mapping.name()).show_ui(ui, |ui| {
                    for map in crate::mesh::TextureMapping::ALL { ui.selectable_value(&mut self.texture_mapping, map, map.name()); }
                });
                if ui.small_button("U · UV Tools").clicked() { self.show_uv_menu = true; }
            } else if self.workspace == Workspace::Scripting {
                ui.label("Equinox Script · .eqx add-ons");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Documentation").on_hover_text("Open user manual, coding guide and add-on guide").clicked() { self.request_documentation(ui.ctx(), None); }
                if ui.small_button("⚙").on_hover_text("Preferences").clicked() { self.request_preferences(ui.ctx()); }
                if ui.selectable_label(self.view.xray, "X-Ray").clicked() { self.view.xray = !self.view.xray; }
                if ui.selectable_label(self.view.overlays, "Overlays").clicked() { self.view.overlays = !self.view.overlays; }
            });
        });
        ui.separator();
    }

    fn workspace_sidebar(&mut self, ui: &mut egui::Ui) {
        self.scene_outliner(ui);
        ui.add_space(6.0);
        match self.workspace {
            Workspace::Shading => {
                ui.heading("SHADING TOOLS");
                ui.separator();
                ui.label("Viewport display");
                ui.selectable_value(&mut self.view.shading, Shading::Wire, "Wireframe");
                ui.selectable_value(&mut self.view.shading, Shading::Solid, "Solid");
                ui.selectable_value(&mut self.view.shading, Shading::Textured, "Material");
                ui.separator();
                ui.label("Shader");
                egui::ComboBox::from_id_salt("shading_side_shader").selected_text(self.view.shader.name()).show_ui(ui, |ui| {
                    for shader in ShaderKind::ALL { ui.selectable_value(&mut self.view.shader, shader, shader.name()); }
                });
                if self.lights.iter().any(|light| light.kind == crate::LightKind::Sun) {
                    ui.weak("Select Sun in the Outliner to edit its power and direction in the right Inspector.");
                } else {
                    ui.add(egui::Slider::new(&mut self.view.sun_intensity, 0.0..=3.0).text("Legacy sun intensity"));
                }
                ui.add(egui::Slider::new(&mut self.view.ambient_strength, 0.0..=1.5).text("Ambient"));
                ui.separator();
                ui.label("Scene lights · quick controls");
                for light in &mut self.lights {
                    ui.collapsing(&light.name, |ui| {
                        ui.add(egui::Slider::new(&mut light.intensity, 0.0..=12.0).text("Power"));
                        ui.add(egui::Slider::new(&mut light.range, 0.5..=30.0).text("Range"));
                        let mut color = Color32::from_rgb((light.color[0]*255.0) as u8, (light.color[1]*255.0) as u8, (light.color[2]*255.0) as u8);
                        if egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed() {
                            light.color = [color.r() as f32/255.0, color.g() as f32/255.0, color.b() as f32/255.0];
                        }
                        ui.add(egui::Slider::new(&mut light.position.x, -10.0..=10.0).text("X"));
                        ui.add(egui::Slider::new(&mut light.position.y, -10.0..=10.0).text("Y"));
                        ui.add(egui::Slider::new(&mut light.position.z, -10.0..=10.0).text("Z"));
                    });
                }
                if ui.button("Add Point Light").clicked() { self.add_light("Point Light", glam::Vec3::new(2.0,2.0,3.0), [1.0,0.86,0.68], 3.0, 8.0); }
            }
            Workspace::Texture => {
                ui.heading("TEXTURE TOOLS");
                ui.separator();
                ui.label("Projection");
                egui::ComboBox::from_id_salt("texture_sidebar_projection").selected_text(self.texture_mapping.name()).show_ui(ui, |ui| {
                    for mapping in crate::mesh::TextureMapping::ALL { ui.selectable_value(&mut self.texture_mapping, mapping, mapping.name()); }
                });
                if ui.button("Smart UV Project").clicked() {
                    self.texture_mapping = self.active.and_then(|i| self.objs.get(i)).map(|o| o.mesh.smart_uv_mapping()).unwrap_or(crate::mesh::TextureMapping::Box);
                    for object in &mut self.objs { object.rev_geo += 1; }
                }
                if ui.button("UV Mapping Options… (U)").clicked() { self.show_uv_menu = true; }
                if ui.button("Load Texture…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() {
                        self.texture_status = match self.load_texture_file(&path.to_string_lossy()) { Ok(()) => self.texture_status.clone(), Err(e) => e };
                    }
                }
                ui.label("Selection overlay follows Vertex / Edge / Face mode in the 3D editor.");
            }
            Workspace::Rendering => {
                ui.heading("RENDER SETTINGS");
                ui.separator();
                ui.selectable_value(&mut self.view.shader, ShaderKind::Cinematic, "Cinematic preview");
                ui.checkbox(&mut self.view.ground_shadows, "Ground shadow preview");
                ui.add(egui::Slider::new(&mut self.view.shadow_strength, 0.0..=1.0).text("Shadow strength"));
                ui.add(egui::Slider::new(&mut self.view.ambient_strength, 0.0..=1.5).text("Ambient fill"));
                if self.lights.iter().any(|light| light.kind == crate::LightKind::Sun) {
                    ui.weak("Directional light power and rotation are edited on the Sun object in the right Inspector.");
                } else {
                    ui.add(egui::Slider::new(&mut self.view.sun_intensity, 0.0..=3.0).text("Legacy sun power"));
                    let mut direction = self.view.sun_direction;
                    let mut changed = false;
                    changed |= ui.add(egui::Slider::new(&mut direction.x, -1.0..=1.0).text("Sun X")).changed();
                    changed |= ui.add(egui::Slider::new(&mut direction.y, -1.0..=1.0).text("Sun Y")).changed();
                    changed |= ui.add(egui::Slider::new(&mut direction.z, -1.0..=1.0).text("Sun Z")).changed();
                    if changed { self.view.sun_direction = direction.normalize_or_zero(); }
                }
                ui.separator();
                ui.label(format!("{} point light(s) in scene", self.lights.len()));
                if ui.button("Add Point Light").clicked() { self.add_light("Point Light", glam::Vec3::new(2.0,2.0,3.0), [1.0,0.86,0.68], 3.0, 8.0); }
                if ui.button("Open Baking Workspace").clicked() { self.workspace = Workspace::Baking; }
            }
            Workspace::Baking => {
                ui.heading("BAKE SETTINGS");
                ui.separator();
                egui::ComboBox::from_id_salt("bake_sidebar_resolution").selected_text(format!("{} × {}", self.bake_resolution, self.bake_resolution)).show_ui(ui, |ui| {
                    for size in [256u32, 512, 1024, 2048, 4096] { ui.selectable_value(&mut self.bake_resolution, size, format!("{size} × {size}")); }
                });
                ui.checkbox(&mut self.bake_with_lighting, "Bake simple diffuse lighting");
                if ui.button("Bake PNG…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_file_name("equinox_baked.png").add_filter("PNG texture", &["png"]).save_file() {
                        self.bake_status = match self.bake_active_texture(&path.to_string_lossy(), self.bake_resolution, self.bake_with_lighting) { Ok(()) => format!("Saved {}", path.display()), Err(e) => e };
                    }
                }
                ui.weak("Current bake has no cast shadows or AO.");
                if !self.bake_status.is_empty() { ui.label(&self.bake_status); }
            }
            Workspace::Scripting => {
                ui.heading("SCRIPTING");
                ui.label("Equinox Script is a restricted scene-editing language.");
                if ui.button("Create Add-on…").clicked() { self.create_addon_dialog(); }
                if ui.button("Open Add-ons Folder").clicked() { Self::open_addon_folder(); }
                if ui.button("Coding Documentation").clicked() { self.request_documentation(ui.ctx(), Some(3)); }
            }
            Workspace::Viewport => {}
        }
        ui.add_space(8.0);
    }

    pub(crate) fn create_addon_dialog(&mut self) {
        let dir = Self::addon_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Some(path) = rfd::FileDialog::new().set_directory(&dir).set_file_name("my_addon.eqx").add_filter("Equinox add-on", &["eqx"]).save_file() {
            let template = "# Equinox Add-on — version 0.1.0\n# Safe scene commands only.\ncube MyObject\nselect all\nmove 0 0 1\n";
            self.script_output = match std::fs::write(&path, template) { Ok(()) => format!("Created add-on: {}", path.display()), Err(e) => format!("Could not create add-on: {e}") };
        }
    }

    pub(crate) fn open_addon_folder() {
        let path = Self::addon_dir();
        let _ = std::fs::create_dir_all(&path);
        #[cfg(windows)] { let _ = std::process::Command::new("explorer.exe").arg(&path).spawn(); }
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, title) in [(PropTab::Object, "Object"), (PropTab::Modifiers, "Modifiers"), (PropTab::View, "View")] {
                ui.selectable_value(&mut self.tab, tab, title);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
            PropTab::Object => self.object_properties(ui),
            PropTab::Modifiers => self.modifier_properties(ui),
            PropTab::View => self.view_properties(ui),
        });
    }

    fn object_properties(&mut self, ui: &mut egui::Ui) {
        if let Some(index) = self.selected_light { self.light_properties(ui, index); return; }
        if self.camera_selected { self.camera_properties(ui); return; }
        let Some(i) = self.active.filter(|&i| i < self.objs.len()) else {
            ui.label("No active object.");
            return;
        };
        let mut changed = false;
        let obj = &mut self.objs[i];
        ui.heading("Transform");
        ui.label("Name");
        ui.text_edit_singleline(&mut obj.name);
        ui.separator();
        ui.label("Location");
        ui.horizontal(|ui| {
            changed |= ui.add(egui::DragValue::new(&mut obj.pos.x).speed(0.05).prefix("X ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut obj.pos.y).speed(0.05).prefix("Y ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut obj.pos.z).speed(0.05).prefix("Z ")).changed();
        });
        ui.label("Rotation (radians)");
        let (mut ex, mut ey, mut ez) = obj.rot.to_euler(glam::EulerRot::XYZ);
        ui.horizontal(|ui| {
            changed |= ui.add(egui::DragValue::new(&mut ex).speed(0.02).prefix("X ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut ey).speed(0.02).prefix("Y ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut ez).speed(0.02).prefix("Z ")).changed();
        });
        if changed { obj.rot = glam::Quat::from_euler(glam::EulerRot::XYZ, ex, ey, ez); }
        ui.label("Scale");
        ui.horizontal(|ui| {
            changed |= ui.add(egui::DragValue::new(&mut obj.scale.x).speed(0.02).prefix("X ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut obj.scale.y).speed(0.02).prefix("Y ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut obj.scale.z).speed(0.02).prefix("Z ")).changed();
        });
        ui.separator();
        ui.heading("Mesh");
        ui.label(format!("{} vertices", obj.mesh.verts.len()));
        ui.label(format!("{} edges", obj.mesh.edges().len()));
        ui.label(format!("{} faces", obj.mesh.faces.len()));
        ui.checkbox(&mut obj.visible, "Visible");
        let smooth_changed = ui.checkbox(&mut obj.smooth, "Smooth shading").changed();
        if changed || smooth_changed { obj.touch(); }
    }

    fn light_properties(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some(light) = self.lights.get_mut(index) else { ui.label("Light no longer exists."); return; };
        ui.heading(format!("{} Light", light.kind.name()));
        ui.text_edit_singleline(&mut light.name);
        ui.separator();
        ui.label("Transform · Location");
        ui.horizontal(|ui| { ui.add(egui::DragValue::new(&mut light.position.x).speed(0.05).prefix("X ")); ui.add(egui::DragValue::new(&mut light.position.y).speed(0.05).prefix("Y ")); ui.add(egui::DragValue::new(&mut light.position.z).speed(0.05).prefix("Z ")); });
        let (rx, ry, rz) = light.rotation.to_euler(glam::EulerRot::XYZ);
        let (mut x, mut y, mut z) = (rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
        ui.label("Rotation · Degrees");
        let mut rotated = false;
        ui.horizontal(|ui| { rotated |= ui.add(egui::DragValue::new(&mut x).speed(0.5).prefix("X ")).changed(); rotated |= ui.add(egui::DragValue::new(&mut y).speed(0.5).prefix("Y ")).changed(); rotated |= ui.add(egui::DragValue::new(&mut z).speed(0.5).prefix("Z ")).changed(); });
        if rotated { light.rotation = glam::Quat::from_euler(glam::EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians()); }
        ui.separator();
        ui.label("Light settings");
        ui.checkbox(&mut light.visible, "Visible / enabled");
        ui.add(egui::Slider::new(&mut light.intensity, 0.0..=30.0).text("Power"));
        let mut color = Color32::from_rgb((light.color[0]*255.0).clamp(0.0,255.0) as u8, (light.color[1]*255.0).clamp(0.0,255.0) as u8, (light.color[2]*255.0).clamp(0.0,255.0) as u8);
        if egui::color_picker::color_edit_button_srgba(ui, &mut color, egui::color_picker::Alpha::Opaque).changed() { light.color = [color.r() as f32/255.0, color.g() as f32/255.0, color.b() as f32/255.0]; }
        if light.kind != crate::LightKind::Sun { ui.add(egui::Slider::new(&mut light.range, 0.1..=50.0).text("Range")); }
        if light.kind == crate::LightKind::Area { ui.add(egui::Slider::new(&mut light.size, 0.05..=10.0).text("Size")); }
        if light.kind == crate::LightKind::Spot {
            let mut spot_degrees = light.spot_angle.to_degrees();
            if ui.add(egui::Slider::new(&mut spot_degrees, 5.0..=120.0).text("Spot angle")).changed() { light.spot_angle = spot_degrees.to_radians(); }
        }
        ui.checkbox(&mut light.cast_shadows, "Cast ground shadow");
        ui.separator();
        ui.weak("Point, Spot and Area lights contribute to the current fast material preview. Sun controls directional lighting. Ground shadows are a simple Z=0 preview.");
    }

    fn camera_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("CAMERA");
        ui.text_edit_singleline(&mut self.scene_camera.name);
        ui.separator();
        ui.label("Transform · Location");
        ui.horizontal(|ui| { ui.add(egui::DragValue::new(&mut self.scene_camera.position.x).speed(0.05).prefix("X ")); ui.add(egui::DragValue::new(&mut self.scene_camera.position.y).speed(0.05).prefix("Y ")); ui.add(egui::DragValue::new(&mut self.scene_camera.position.z).speed(0.05).prefix("Z ")); });
        let (rx, ry, rz) = self.scene_camera.rotation.to_euler(glam::EulerRot::XYZ);
        let (mut x, mut y, mut z) = (rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
        ui.label("Rotation · Degrees");
        let mut rotated = false;
        ui.horizontal(|ui| { rotated |= ui.add(egui::DragValue::new(&mut x).speed(0.5).prefix("X ")).changed(); rotated |= ui.add(egui::DragValue::new(&mut y).speed(0.5).prefix("Y ")).changed(); rotated |= ui.add(egui::DragValue::new(&mut z).speed(0.5).prefix("Z ")).changed(); });
        if rotated { self.scene_camera.rotation = glam::Quat::from_euler(glam::EulerRot::XYZ, x.to_radians(), y.to_radians(), z.to_radians()); }
        ui.separator();
        ui.checkbox(&mut self.scene_camera.visible, "Visible in viewport");
        ui.checkbox(&mut self.scene_camera.active, "Active scene camera");
        ui.checkbox(&mut self.scene_camera.orthographic, "Orthographic projection");
        if self.scene_camera.orthographic { ui.add(egui::Slider::new(&mut self.scene_camera.ortho_scale, 0.1..=100.0).text("Orthographic scale")); }
        else { ui.add(egui::Slider::new(&mut self.scene_camera.lens_mm, 12.0..=200.0).text("Focal length (mm)")); }
        ui.add(egui::DragValue::new(&mut self.scene_camera.clip_start).speed(0.01).prefix("Clip start "));
        ui.add(egui::DragValue::new(&mut self.scene_camera.clip_end).speed(1.0).prefix("Clip end "));
        if ui.button("Align viewport to camera").clicked() {
            let forward = self.scene_camera.rotation * -glam::Vec3::Z;
            self.cam.fov = (2.0 * (24.0 / (2.0 * self.scene_camera.lens_mm.max(12.0))).atan()).clamp(0.1, 2.5);
            self.cam.ortho = self.scene_camera.orthographic;
            self.cam.dist = if self.scene_camera.orthographic {
                (self.scene_camera.ortho_scale * 0.5 / (self.cam.fov * 0.5).tan()).max(0.1)
            } else { 10.0 };
            self.cam.target = self.scene_camera.position + forward * self.cam.dist;
            self.cam.look_along(-forward);
        }
        ui.weak("This scene camera has its own transform and lens settings. Align viewport copies its view approximately; it does not yet create a locked live camera view.");
    }

    fn modifier_properties(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.active.filter(|&i| i < self.objs.len()) else {
            ui.label("Select an object to add modifiers.");
            return;
        };
        let mut changed = false;
        let mut remove_at = None;
        let obj = &mut self.objs[i];
        ui.heading("Modifier Stack");
        if obj.mods.is_empty() { ui.weak("No modifiers yet."); }
        for mi in 0..obj.mods.len() {
            let title = obj.mods[mi].kind.name().to_owned();
            let mut remove = false;
            ui.collapsing(format!("{}  #{mi}", title), |ui| {
                let md = &mut obj.mods[mi];
                changed |= ui.checkbox(&mut md.enabled, "Enabled").changed();
                match &mut md.kind {
                    ModKind::Mirror { axes, merge } => {
                        ui.label("Mirror axes");
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut axes[0], "X").changed();
                            changed |= ui.checkbox(&mut axes[1], "Y").changed();
                            changed |= ui.checkbox(&mut axes[2], "Z").changed();
                        });
                        changed |= ui.add(egui::Slider::new(merge, 0.0..=0.05).text("Merge distance")).changed();
                    }
                    ModKind::Subsurf { levels } => {
                        changed |= ui.add(egui::Slider::new(levels, 1..=4).text("Viewport levels")).changed();
                    }
                    ModKind::Decimate { ratio } => {
                        changed |= ui.add(egui::Slider::new(ratio, 0.05..=1.0).text("Ratio")).changed();
                    }
                    ModKind::Smooth { iterations, factor } => {
                        changed |= ui.add(egui::Slider::new(iterations, 1..=30).text("Iterations")).changed();
                        changed |= ui.add(egui::Slider::new(factor, 0.0..=1.0).text("Factor")).changed();
                    }
                    ModKind::Bevel { width } => {
                        changed |= ui.add(egui::Slider::new(width, 0.001..=0.5).text("Width")).changed();
                    }
                    ModKind::FillHoles => { ui.weak("Caps closed boundary loops automatically."); }
                }
                remove = ui.small_button("Remove modifier").clicked();
            });
            if remove { remove_at = Some(mi); }
        }
        if let Some(mi) = remove_at { obj.mods.remove(mi); changed = true; }
        ui.separator();
        ui.label("Add Modifier");
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Mirror", ModKind::Mirror { axes: [true, false, false], merge: 0.001 }),
                ("Subdivision", ModKind::Subsurf { levels: 1 }),
                ("Decimate", ModKind::Decimate { ratio: 0.5 }),
                ("Smooth", ModKind::Smooth { iterations: 5, factor: 0.5 }),
                ("Bevel", ModKind::Bevel { width: 0.1 }),
                ("Fill Holes", ModKind::FillHoles),
            ] {
                if ui.small_button(label).clicked() {
                    obj.mods.push(Modifier { kind, enabled: true });
                    changed = true;
                }
            }
        });
        if changed { obj.touch(); }
    }

    fn view_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("Viewport");
        ui.checkbox(&mut self.view.grid, "Grid");
        ui.checkbox(&mut self.view.overlays, "Overlays");
        ui.checkbox(&mut self.view.xray, "X-Ray");
        ui.checkbox(&mut self.view.backcull, "Back-face culling");
        ui.checkbox(&mut self.view.ground_shadows, "Ground shadow preview");
        ui.add(egui::Slider::new(&mut self.view.shadow_strength, 0.0..=1.0).text("Shadow strength"));
        ui.checkbox(&mut self.settings.overlay_verts, "Show edit vertices");
        ui.checkbox(&mut self.settings.wire_on_solid, "Wire overlay on solid");
        ui.separator();
        ui.label("Render mode");
        ui.radio_value(&mut self.view.shading, Shading::Wire, "Wireframe");
        ui.radio_value(&mut self.view.shading, Shading::Solid, "Solid");
        ui.radio_value(&mut self.view.shading, Shading::Textured, "Textured");
        ui.separator();
        ui.label("Viewport shader");
        for shader in ShaderKind::ALL {
            ui.radio_value(&mut self.view.shader, shader, shader.name());
        }
        ui.separator();
        ui.label("Navigation");
        ui.radio_value(&mut self.settings.input, InputMode::Mouse, "Mouse");
        ui.radio_value(&mut self.settings.input, InputMode::Touchpad, "Touchpad");
    }

    fn file_window(&mut self, ctx: &egui::Context) {
        if !self.show_file { return; }
        let mut open = self.show_file;
        let mut close_requested = false;
        let _response = egui::Window::new("File Operation Result").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(&self.file_msg);
            if ui.button("Close").clicked() { close_requested = true; }
        });
        if close_requested { open = false; }
        self.show_file = open;
    }

    fn preferences_window(&mut self, ctx: &egui::Context) {
        if !self.show_prefs { return; }
        let mut open = self.show_prefs;
        let mut done = false;
        let _response = egui::Window::new("Equinox 0.1.0 Preferences")
            .id(egui::Id::new("equinox_preferences_window"))
            .open(&mut open)
            .default_pos(egui::pos2(48.0, 52.0))
            .default_width(460.0)
            .default_height(620.0)
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.heading("Language / Язык");
                egui::ComboBox::from_label("Interface language")
                    .selected_text(["English", "Русский", "Español", "Deutsch"][self.settings.language.min(3)])
                    .show_ui(ui, |ui| {
                        for (index, label) in [(0, "English"), (1, "Русский"), (2, "Español"), (3, "Deutsch")] {
                            ui.selectable_value(&mut self.settings.language, index, label);
                        }
                    });
                ui.separator();
                ui.heading(self.tr("Appearance", "Внешний вид", "Apariencia", "Darstellung"));
                ui.horizontal(|ui| {
                    ui.label("Theme");
                    ui.selectable_value(&mut self.settings.ui_mode, UiMode::Light, "Light");
                    ui.selectable_value(&mut self.settings.ui_mode, UiMode::Dark, "Dark");
                });
                ui.horizontal(|ui| {
                    ui.label("UI style");
                    ui.selectable_value(&mut self.settings.classic_ui, false, "Standard");
                    ui.selectable_value(&mut self.settings.classic_ui, true, "Classic");
                });
                if self.settings.classic_ui {
                    ui.add(egui::Slider::new(&mut self.settings.classic_brightness, -0.35..=0.35).text("Surface brightness"));
                    ui.add(egui::Slider::new(&mut self.settings.classic_warmth, -1.0..=1.0).text("Warm ↔ Cool"));
                    ui.weak("Classic mode has no custom hue picker. Adjust only surface brightness and warm/cool temperature.");
                } else {
                    let mut accent = Color32::from_rgb(self.settings.custom_accent[0], self.settings.custom_accent[1], self.settings.custom_accent[2]);
                    ui.horizontal(|ui| {
                        ui.label("Custom accent palette");
                        if egui::color_picker::color_edit_button_srgba(ui, &mut accent, egui::color_picker::Alpha::Opaque).changed() {
                            self.settings.custom_accent = [accent.r(), accent.g(), accent.b()];
                        }
                    });
                    ui.weak("Standard mode uses neutral surfaces and your custom accent color.");
                }
                ui.add(egui::Slider::new(&mut self.settings.ui_scale, 0.8..=1.3).text("Interface scale"));
                ui.checkbox(&mut self.settings.show_tool_shelf, "Show workspace tool shelf");
                ui.checkbox(&mut self.settings.show_properties, "Show right Properties panel in all workspaces");
                if ui.button("Restore Default Panel Layout").clicked() {
                    self.settings.tool_shelf_width = 124.0;
                    self.settings.properties_width = 310.0;
                    self.settings.panel_layout_generation = self.settings.panel_layout_generation.wrapping_add(1);
                    self.settings.show_tool_shelf = true;
                    self.settings.show_properties = true;
                }
                ui.weak("Drag a panel edge to resize it. The current layout supports resizable side shelves; free docking and detachable panels are not available yet.");
                ui.separator();
                ui.heading("Input & Navigation");
                ui.radio_value(&mut self.settings.input, InputMode::Mouse, "Mouse controls");
                ui.radio_value(&mut self.settings.input, InputMode::Touchpad, "Touchpad controls");
                ui.add(egui::Slider::new(&mut self.settings.orbit_sens, 0.1..=3.0).text("Orbit sensitivity"));
                ui.add(egui::Slider::new(&mut self.settings.pan_sens, 0.1..=3.0).text("Pan sensitivity"));
                ui.add(egui::Slider::new(&mut self.settings.zoom_sens, 0.1..=3.0).text("Zoom sensitivity"));
                ui.checkbox(&mut self.settings.invert_zoom, "Invert zoom direction");
                ui.separator();
                ui.heading("Autosave & Recovery");
                ui.checkbox(&mut self.settings.autosave_enabled, "Enable automatic scene recovery");
                ui.add(egui::Slider::new(&mut self.settings.autosave_interval_secs, 30..=600).text("Autosave interval (seconds)"));
                ui.label(format!("Recovery file: {}", self.autosave_path.display()));
                if ui.button("Save recovery snapshot now").clicked() { self.save_autosave(); }
                ui.separator();
                ui.heading("Performance");
                let mut low = self.settings.low_end;
                if ui.checkbox(&mut low, "Low-end device mode").changed() { self.settings.set_low_end(low); }
                ui.add(egui::Slider::new(&mut self.settings.max_view_subsurf, 0..=4).text("Viewport subdivision cap"));
                ui.add(egui::Slider::new(&mut self.settings.undo_steps, 4..=80).text("Undo steps"));
                ui.separator();
                if ui.button("Open Documentation").clicked() { self.request_documentation(ctx, None); }
                if ui.button("Done").clicked() { done = true; }
            });
        // Do not dismiss this window on an outside click. The same pointer click
        // that opens it from the top menu is still reported in this frame; an
        // outside-click check here would immediately close the freshly opened
        // window before the user can interact with it. Use the title-bar close
        // button or the explicit Done button instead.
        self.show_prefs = open && !done;
    }

    fn apply_editor_appearance(&self, ctx: &egui::Context) {
        use egui::Stroke;
        let accent = if self.settings.classic_ui {
            let warmth = self.settings.classic_warmth.clamp(-1.0, 1.0) * 24.0;
            Color32::from_rgb((78.0 + warmth).clamp(0.0, 255.0) as u8, 116, (154.0 - warmth).clamp(0.0, 255.0) as u8)
        } else {
            Color32::from_rgb(self.settings.custom_accent[0], self.settings.custom_accent[1], self.settings.custom_accent[2])
        };
        let (mut panel, mut window, mut extreme, text, mut visuals) = if self.settings.classic_ui {
            match self.settings.ui_mode {
                UiMode::Light => (Color32::from_rgb(232,233,235), Color32::from_rgb(248,249,250), Color32::WHITE, Color32::from_rgb(38,41,45), egui::Visuals::light()),
                UiMode::Dark => (Color32::from_rgb(48,50,53), Color32::from_rgb(59,61,65), Color32::from_rgb(31,33,36), Color32::from_rgb(225,228,231), egui::Visuals::dark()),
            }
        } else if self.settings.ui_mode == UiMode::Dark {
            (Color32::from_rgb(37,42,47), Color32::from_rgb(46,52,58), Color32::from_rgb(27,31,35), Color32::from_rgb(222,228,231), egui::Visuals::dark())
        } else {
            // Standard: neutral surfaces, user-selected accent only; no fixed pastel presets.
            (Color32::from_rgb(237,240,243), Color32::from_rgb(249,250,252), Color32::from_rgb(255,255,255), Color32::from_rgb(39,46,53), egui::Visuals::light())
        };
        if self.settings.classic_ui {
            let brightness = self.settings.classic_brightness * 70.0;
            let warmth = self.settings.classic_warmth * 18.0;
            let adjust = |c: Color32| -> Color32 {
                Color32::from_rgb(
                    (c.r() as f32 + brightness + warmth).clamp(0.0,255.0) as u8,
                    (c.g() as f32 + brightness).clamp(0.0,255.0) as u8,
                    (c.b() as f32 + brightness - warmth).clamp(0.0,255.0) as u8,
                )
            };
            panel = adjust(panel); window = adjust(window); extreme = adjust(extreme);
        }
        let zoom = self.settings.ui_scale.clamp(0.8, 1.3);
        if (ctx.zoom_factor() - zoom).abs() > 0.001 { ctx.set_zoom_factor(zoom); }
        visuals.panel_fill = panel;
        visuals.window_fill = window;
        visuals.extreme_bg_color = extreme;
        visuals.faint_bg_color = if self.settings.ui_mode == UiMode::Dark { panel.gamma_multiply(1.12) } else { panel.gamma_multiply(1.025) };
        visuals.code_bg_color = if self.settings.ui_mode == UiMode::Dark { panel.gamma_multiply(0.82) } else { panel.gamma_multiply(0.92) };
        visuals.override_text_color = Some(text);
        visuals.hyperlink_color = accent;
        visuals.selection.bg_fill = accent.gamma_multiply(if self.settings.ui_mode == UiMode::Dark { 0.24 } else { 0.22 });
        visuals.selection.stroke = Stroke::new(1.25_f32, accent);
        visuals.window_rounding = 8.0.into();
        visuals.menu_rounding = 6.0.into();
        visuals.window_stroke = Stroke::new(1.0_f32, accent.gamma_multiply(0.25));
        visuals.button_frame = true;
        visuals.collapsing_header_frame = true;
        visuals.striped = true;
        visuals.slider_trailing_fill = true;
        for w in [&mut visuals.widgets.inactive, &mut visuals.widgets.noninteractive, &mut visuals.widgets.hovered, &mut visuals.widgets.active, &mut visuals.widgets.open] {
            w.fg_stroke = Stroke::new(1.0_f32, text);
            w.bg_stroke = Stroke::new(1.0_f32, if self.settings.ui_mode == UiMode::Dark { accent.gamma_multiply(0.26) } else { accent.gamma_multiply(0.30) });
            w.rounding = 6.0.into();
        }
        if self.settings.ui_mode == UiMode::Dark {
            visuals.widgets.inactive.bg_fill = Color32::from_rgb(54,60,66);
            visuals.widgets.inactive.weak_bg_fill = accent.gamma_multiply(0.12);
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(66,73,80);
            visuals.widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.21);
            visuals.widgets.active.bg_fill = Color32::from_rgb(73,81,88);
            visuals.widgets.active.weak_bg_fill = accent.gamma_multiply(0.28);
            visuals.widgets.open.bg_fill = Color32::from_rgb(61,68,74);
            visuals.widgets.open.weak_bg_fill = accent.gamma_multiply(0.18);
        } else {
            visuals.widgets.inactive.bg_fill = if self.settings.classic_ui { Color32::from_rgb(243,244,245) } else { panel.gamma_multiply(1.015) };
            visuals.widgets.inactive.weak_bg_fill = accent.gamma_multiply(0.075);
            visuals.widgets.hovered.bg_fill = accent.gamma_multiply(if self.settings.classic_ui { 0.16 } else { 0.18 });
            visuals.widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.22);
            visuals.widgets.active.bg_fill = accent.gamma_multiply(0.30);
            visuals.widgets.active.weak_bg_fill = accent.gamma_multiply(0.34);
            visuals.widgets.open.bg_fill = accent.gamma_multiply(0.14);
            visuals.widgets.open.weak_bg_fill = accent.gamma_multiply(0.18);
        }
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(7.0, 5.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            style.spacing.indent = 16.0;
        });
    }

    fn add_window(&mut self, ctx: &egui::Context) {
        let Some(pos) = self.add_menu else { return; };
        let mut open = true;
        let mut create_mesh: Option<(&'static str, Mesh)> = None;
        let mut create_light: Option<(crate::LightKind, &'static str, glam::Vec3, [f32; 3], f32, f32)> = None;
        let mut create_camera = false;
        let mut set_color: Option<[f32; 3]> = None;
        let _response = egui::Window::new("Add")
            .fixed_pos(pos).title_bar(true).resizable(false).collapsible(false).open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_width(220.0);
                ui.label(egui::RichText::new("MESH").small().strong());
                for (name, mesh) in [
                    ("Cube", Mesh::cube()), ("Plane", Mesh::plane()),
                    ("UV Sphere", Mesh::uv_sphere(24, 12)), ("Cylinder", Mesh::cylinder(24)),
                    ("Cone", Mesh::cone(24)), ("Torus", Mesh::torus(24, 12)),
                ] {
                    if ui.button(name).clicked() { create_mesh = Some((name, mesh)); }
                }
                ui.separator();
                ui.menu_button("Light Source", |ui| {
                    if ui.button("Point Light").clicked() { create_light = Some((crate::LightKind::Point, "Point Light", glam::Vec3::new(2.0,2.0,3.0), [1.0,0.86,0.68], 3.0, 8.0)); }
                    if ui.button("Warm Point Light").clicked() { create_light = Some((crate::LightKind::Point, "Warm Light", glam::Vec3::new(-2.0,1.5,2.0), [1.0,0.62,0.32], 4.0, 10.0)); }
                    if ui.button("Cool Point Light").clicked() { create_light = Some((crate::LightKind::Point, "Cool Light", glam::Vec3::new(2.0,-2.0,2.5), [0.48,0.68,1.0], 3.0, 9.0)); }
                    if ui.button("Spot Light").clicked() { create_light = Some((crate::LightKind::Spot, "Spot Light", glam::Vec3::new(2.0,-2.0,3.0), [1.0,0.92,0.78], 4.0, 12.0)); }
                    if ui.button("Area Light").clicked() { create_light = Some((crate::LightKind::Area, "Area Light", glam::Vec3::new(0.0,-3.0,4.0), [1.0,0.92,0.82], 5.0, 12.0)); }
                    if ui.button("Sun (Directional)").clicked() { create_light = Some((crate::LightKind::Sun, "Sun", glam::Vec3::new(0.0,0.0,4.0), [1.0,1.0,0.92], 1.5, 0.0)); }
                });
                if ui.button("Camera").clicked() { create_camera = true; }
                ui.menu_button("Material Color", |ui| {
                    for (name, rgb) in [
                        ("Neutral", [0.72,0.74,0.76]), ("Warm", [0.82,0.56,0.34]),
                        ("Red", [0.78,0.20,0.22]), ("Yellow", [0.88,0.70,0.22]),
                        ("Green", [0.22,0.58,0.36]), ("Blue", [0.20,0.40,0.78]),
                        ("Violet", [0.52,0.32,0.72]),
                    ] {
                        if ui.button(name).clicked() { set_color = Some(rgb); }
                    }
                });
            });
        if let Some((name, mesh)) = create_mesh {
            self.push_undo(); self.add_object(name, mesh); self.add_menu = None;
        } else if let Some((kind, name, position, color, intensity, range)) = create_light {
            self.add_light_kind(kind, name, position, color, intensity, range);
            self.add_menu = None;
        } else if create_camera {
            self.add_scene_camera();
            self.add_menu = None;
        } else if let Some(color) = set_color {
            if let Some(index) = self.active {
                self.push_undo();
                if let Some(object) = self.objs.get_mut(index) { object.color = color; object.touch(); }
            }
            self.add_menu = None;
        } else if !open {
            self.add_menu = None;
        }
    }

    fn first_run_window(&mut self, ctx: &egui::Context) {
        if !self.settings.first_run { return; }
        egui::Window::new("Welcome to Equinox 0.1.0")
            .collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.heading("Make Equinox yours");
                ui.label("Choose your language, appearance and navigation. Everything can be changed later in Preferences.");
                ui.separator();
                egui::ComboBox::from_label("Language").selected_text(["English","Русский","Español","Deutsch"][self.settings.language.min(3)]).show_ui(ui, |ui| {
                    for (index,label) in [(0,"English"),(1,"Русский"),(2,"Español"),(3,"Deutsch")] { ui.selectable_value(&mut self.settings.language,index,label); }
                });
                ui.label("Interface mode");
                ui.horizontal(|ui| { ui.selectable_value(&mut self.settings.ui_mode, UiMode::Light, "Light"); ui.selectable_value(&mut self.settings.ui_mode, UiMode::Dark, "Dark"); });
                ui.label("Interface style");
                ui.horizontal(|ui| { ui.selectable_value(&mut self.settings.classic_ui, false, "Standard"); ui.selectable_value(&mut self.settings.classic_ui, true, "Classic"); });
                if self.settings.classic_ui {
                    ui.add(egui::Slider::new(&mut self.settings.classic_brightness,-0.35..=0.35).text("Brightness"));
                    ui.add(egui::Slider::new(&mut self.settings.classic_warmth,-1.0..=1.0).text("Warm / Cool"));
                } else {
                    let mut accent = Color32::from_rgb(self.settings.custom_accent[0],self.settings.custom_accent[1],self.settings.custom_accent[2]);
                    ui.horizontal(|ui| { ui.label("Accent palette"); if egui::color_picker::color_edit_button_srgba(ui,&mut accent,egui::color_picker::Alpha::Opaque).changed() { self.settings.custom_accent=[accent.r(),accent.g(),accent.b()]; } });
                }
                ui.separator();
                ui.label("Navigation style");
                ui.horizontal(|ui| {
                    if ui.add_sized([120.0,38.0],egui::Button::new("Mouse")).clicked() { self.settings.input=InputMode::Mouse; self.settings.first_run=false; }
                    if ui.add_sized([120.0,38.0],egui::Button::new("Touchpad")).clicked() { self.settings.input=InputMode::Touchpad; self.settings.first_run=false; }
                });
                if ui.button("Documentation").clicked() { self.request_documentation(ctx, None); }
                if ui.button("Continue").clicked() { self.settings.first_run=false; }
            });
    }

    fn rename_window(&mut self, ctx: &egui::Context) {
        if !self.show_rename { return; }
        let mut open = self.show_rename;
        let mut commit = false;
        let mut cancel = false;
        let _response = egui::Window::new("Rename object").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label("New object name");
            let response = ui.text_edit_singleline(&mut self.rename_buffer);
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { commit = true; }
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() { commit = true; }
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        });
        if commit {
            if let Some(i) = self.active.filter(|&i| i < self.objs.len()) {
                let name = self.rename_buffer.trim().to_owned();
                if !name.is_empty() {
                    self.push_undo();
                    self.objs[i].name = name;
                }
            }
            open = false;
        }
        if cancel { open = false; }
        self.show_rename = open;
    }
}

impl App {
    pub(crate) fn addon_dir() -> std::path::PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        base.join("Equinox").join("addons")
    }

    pub(crate) fn discover_addons() -> Vec<std::path::PathBuf> {
        let dir = Self::addon_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|s| s.to_str()).map_or(false, |e| e.eq_ignore_ascii_case("eqx")))
            .collect();
        paths.sort();
        paths
    }

    fn uv_mapping_window(&mut self, ctx: &egui::Context) {
        if !self.show_uv_menu { return; }
        let mut open = self.show_uv_menu;
        let mut apply_requested = false;
        let _response = egui::Window::new("UV Mapping & Projection")
            .id(egui::Id::new("equinox_uv_mapping_window"))
            .open(&mut open)
            .default_pos(egui::pos2(120.0, 80.0))
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.label("Choose a projection for the active mesh. The UV editor preview updates immediately.");
                ui.separator();
                ui.label("Projection method");
                egui::ComboBox::from_id_salt("uv_mapping_dialog")
                    .selected_text(self.texture_mapping.name())
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        for mapping in crate::mesh::TextureMapping::ALL {
                            ui.selectable_value(&mut self.texture_mapping, mapping, mapping.name());
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Smart UV Project").on_hover_text("Choose a projection from the mesh proportions and surface normals").clicked() {
                        self.texture_mapping = self.active
                            .and_then(|i| self.objs.get(i))
                            .map(|o| o.mesh.smart_uv_mapping())
                            .unwrap_or(crate::mesh::TextureMapping::Box);
                    }
                    if ui.button("Box / Face Aware").clicked() {
                        self.texture_mapping = crate::mesh::TextureMapping::Box;
                    }
                });
                ui.separator();
                ui.label("Projection orientation");
                ui.horizontal(|ui| {
                    for (label, mapping) in [
                        ("Top", crate::mesh::TextureMapping::Top),
                        ("Front", crate::mesh::TextureMapping::Front),
                        ("Side", crate::mesh::TextureMapping::Side),
                    ] {
                        if ui.selectable_label(self.texture_mapping == mapping, label).clicked() {
                            self.texture_mapping = mapping;
                        }
                    }
                });
                ui.separator();
                ui.label("UV controls");
                ui.label("In Edit Mode, select vertices, edges or faces. Drag the highlighted UV points in the left editor to offset their face corners.");
                ui.horizontal(|ui| {
                    if ui.button("Open Texture Workspace").clicked() {
                        self.workspace = Workspace::Texture;
                        self.view.shading = Shading::Textured;
                    }
                    if ui.button("Apply Projection").clicked() {
                        for object in &mut self.objs { object.rev_geo += 1; }
                        self.texture_status = format!("Applied {} projection preview", self.texture_mapping.name());
                        apply_requested = true;
                    }
                });
            });
        if apply_requested { open = false; }
        self.show_uv_menu = open;
    }

    fn documentation_window(&mut self, ctx: &egui::Context) {
        if !self.show_docs { return; }
        let mut open = self.show_docs;
        let _response = egui::Window::new("Equinox 0.1.0 Documentation")
            .id(egui::Id::new("equinox_documentation_window"))
            .open(&mut open)
            .default_pos(egui::pos2(100.0, 60.0))
            .default_width(720.0)
            .default_height(560.0)
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Language:");
                    for (idx, label) in [(0, "English"), (1, "Русский"), (2, "Español"), (3, "Deutsch")] {
                        ui.selectable_value(&mut self.docs_language, idx, label);
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for (idx, label) in [(0, "Modeling"), (1, "UV & Textures"), (2, "Import / Export"), (3, "Coding"), (4, "Add-ons & MCP"), (5, "Rendering & Baking")] {
                        ui.selectable_value(&mut self.docs_tab, idx, label);
                    }
                });
                ui.separator();
                let lang = self.docs_language.min(3);
                match (lang, self.docs_tab) {
                    (0, 0) => {
                        ui.heading("Modeling workflow");
                        ui.label("Equinox is a polygon modeling editor. Use Object Mode to transform complete objects and Edit Mode to work with vertices, edges and faces.");
                        ui.label("Shortcuts: Tab — Object/Edit, G — Move, R — Rotate, S — Scale, E — Extrude, I — Inset, Ctrl+R — Loop Cut, K — Knife, X — Delete, U — UV tools.");
                        ui.label("Use the Add menu for primitives. The modifier panel contains Mirror, Subdivision Surface, Decimate, Smooth and Bevel.");
                    }
                    (1, 0) => {
                        ui.heading("Моделирование");
                        ui.label("Equinox — редактор полигональных моделей. Object Mode перемещает целые объекты, Edit Mode позволяет выбирать вершины, рёбра и грани.");
                        ui.label("Клавиши: Tab — Object/Edit, G — перемещение, R — вращение, S — масштаб, E — выдавливание, I — inset, Ctrl+R — Loop Cut, K — Knife, X — удаление, U — UV-инструменты.");
                        ui.label("В меню Add находятся примитивы. В панели модификаторов доступны Mirror, Subdivision Surface, Decimate, Smooth и Bevel.");
                    }
                    (2, 0) => {
                        ui.heading("Flujo de modelado");
                        ui.label("Equinox es un editor de modelado poligonal. Object Mode transforma objetos completos y Edit Mode permite editar vértices, aristas y caras.");
                        ui.label("Atajos: Tab — Object/Edit, G — mover, R — rotar, S — escalar, E — extruir, I — inset, Ctrl+R — Loop Cut, K — Knife, X — borrar, U — herramientas UV.");
                    }
                    (3, 0) => {
                        ui.heading("Modellierungs-Workflow");
                        ui.label("Equinox ist ein Polygon-Modellierungseditor. Im Object Mode werden ganze Objekte transformiert; im Edit Mode werden Vertices, Kanten und Flächen bearbeitet.");
                        ui.label("Tasten: Tab — Object/Edit, G — Verschieben, R — Drehen, S — Skalieren, E — Extrudieren, I — Inset, Ctrl+R — Loop Cut, K — Knife, X — Löschen, U — UV-Werkzeuge.");
                    }
                    (0, 1) => {
                        ui.heading("UV and texture workflow");
                        ui.label("Load a PNG or JPEG texture in the Texture workspace. The left panel shows the image and the projected mesh topology; the right panel shows the 3D material preview.");
                        ui.label("Press U or use the UV Mapping menu to choose a projection. In Edit Mode, select mesh components and drag highlighted UV corners to adjust per-face-corner offsets. These offsets are saved in scene recovery data.");
                        ui.label("Smart UV Project chooses a starting projection from mesh proportions. It is an automatic projection helper, not a seam-aware unwrap solver.");
                    }
                    (1, 1) => {
                        ui.heading("UV и текстуры");
                        ui.label("Загрузите PNG или JPEG в рабочем пространстве Texture. Слева отображается текстура с сеткой проекции, справа — предпросмотр материала на 3D-модели.");
                        ui.label("Нажмите U или откройте UV Mapping. В Edit Mode выберите компоненты и перетаскивайте выделенные UV-углы. Смещения сохраняются в автосохранении сцены.");
                        ui.label("Smart UV Project выбирает стартовую проекцию по пропорциям модели. Это помощник автоматической проекции, а не полноценная seam-aware развёртка.");
                    }
                    (2, 1) => {
                        ui.heading("UV y texturas");
                        ui.label("Carga una textura PNG o JPEG en el espacio Texture. La imagen y la topología proyectada aparecen a la izquierda; la vista previa 3D aparece a la derecha.");
                        ui.label("Pulsa U para elegir una proyección. En Edit Mode puedes arrastrar las esquinas UV resaltadas.");
                    }
                    (3, 1) => {
                        ui.heading("UV und Texturen");
                        ui.label("Lade eine PNG- oder JPEG-Textur im Texture-Arbeitsbereich. Links siehst du das Bild mit projizierter Topologie, rechts die 3D-Materialvorschau.");
                        ui.label("Drücke U, um eine Projektion auszuwählen. Im Edit Mode können markierte UV-Ecken gezogen werden.");
                    }
                    (0, 2) => {
                        ui.heading("Import and export");
                        ui.label("Supported import formats: OBJ, STL and ASCII PLY. Supported export formats: OBJ/MTL, binary STL, ASCII PLY and glTF 2.0 (.gltf or .glb, with texture/buffer sidecars where applicable).");
                        ui.label("glTF import supports standard triangle primitives with external binary buffers. Some advanced glTF features such as skins, animations, morph targets and compressed extensions are not supported.");
                    }
                    (1, 2) => {
                        ui.heading("Импорт и экспорт");
                        ui.label("Импорт: OBJ, STL и ASCII PLY. Экспорт: OBJ/MTL, бинарный STL, ASCII PLY, glTF 2.0 (.gltf + .bin + PNG) и бинарный GLB (.glb).");
                        ui.label("Импорт glTF рассчитан на обычные треугольные примитивы с внешними бинарными буферами. Скины, анимации, morph targets и сжатые расширения пока не поддерживаются.");
                    }
                    (2, 2) => {
                        ui.heading("Importación y exportación");
                        ui.label("Importación: OBJ, STL y PLY ASCII. Exportación: OBJ/MTL, STL binario, PLY ASCII, glTF 2.0 y GLB binario.");
                    }
                    (3, 2) => {
                        ui.heading("Import und Export");
                        ui.label("Import: OBJ, STL und ASCII PLY. Export: OBJ/MTL, binäres STL, ASCII PLY, glTF 2.0 und binäres GLB.");
                    }
                    (0, 3) => {
                        ui.heading("Coding in Equinox");
                        ui.label("The Coding workspace uses Equinox Script (.eqx), a small scene automation language. It is not Python, Lua or a general-purpose shell.");
                        ui.label("Workflow: open Coding, write one command per line in the editor, press Run, then inspect Output. Create Add-on saves the same kind of script as a reusable .eqx file.");
                        ui.monospace("# Create objects\ncube Starter_Cube\nplane Ground\nsphere Orb\ncylinder Pillar\n\n# Select and transform\nselect all\nmove 0 0 1\nscale 1.2 1.2 1.2\nrotate 0 0 45\ncolor 0.8 0.4 0.2\n\n# Clear selection / delete\nselect none\nselect all\ndelete_selected");
                        ui.label("Commands: cube NAME, plane NAME, sphere NAME, cylinder NAME, select all, select none, move X Y Z, scale X Y Z, rotate X Y Z (degrees), color R G B (0..1), delete_selected. Lines beginning with # are comments.");
                        ui.label("Select an object before using transforms or color. Scripts are validated in full before edits are applied. There is no shell, filesystem or network access.");
                    }
                    (1, 3) => {
                        ui.heading("Кодинг в Equinox");
                        ui.label("Рабочее пространство Coding использует Equinox Script (.eqx) — небольшой язык автоматизации сцены. Это не Python, Lua и не командная оболочка.");
                        ui.label("Порядок работы: откройте Coding, пишите по одной команде на строку, нажмите Run и проверьте Output. Create Add-on сохраняет сценарий как повторно используемый файл .eqx.");
                        ui.monospace("# Создание объектов\ncube Starter_Cube\nplane Ground\nsphere Orb\ncylinder Pillar\n\n# Выбор и трансформации\nselect all\nmove 0 0 1\nscale 1.2 1.2 1.2\nrotate 0 0 45\ncolor 0.8 0.4 0.2\n\n# Снять выбор / удалить\nselect none\nselect all\ndelete_selected");
                        ui.label("Команды: cube NAME, plane NAME, sphere NAME, cylinder NAME, select all, select none, move X Y Z, scale X Y Z, rotate X Y Z (градусы), color R G B (0..1), delete_selected. Строки с # — комментарии.");
                        ui.label("Перед трансформациями или изменением цвета выберите объект. Весь сценарий проверяется до применения изменений. Доступа к оболочке, файлам и сети нет.");
                    }
                    (2, 3) => {
                        ui.heading("Programación en Equinox");
                        ui.label("El espacio Coding utiliza Equinox Script (.eqx), un pequeño lenguaje para automatizar escenas. No es Python, Lua ni una consola general.");
                        ui.label("Flujo: abre Coding, escribe un comando por línea, pulsa Run y revisa Output. Create Add-on guarda el script como archivo reutilizable .eqx.");
                        ui.monospace("# Crear objetos\ncube Starter_Cube\nplane Ground\nsphere Orb\ncylinder Pillar\n\n# Seleccionar y transformar\nselect all\nmove 0 0 1\nscale 1.2 1.2 1.2\nrotate 0 0 45\ncolor 0.8 0.4 0.2\ndelete_selected");
                        ui.label("Comandos: cube NAME, plane NAME, sphere NAME, cylinder NAME, select all, select none, move X Y Z, scale X Y Z, rotate X Y Z (grados), color R G B (0..1), delete_selected. # inicia comentarios.");
                        ui.label("Selecciona un objeto antes de transformarlo o cambiar su color. El script completo se valida antes de modificar la escena. No hay acceso a shell, archivos ni red.");
                    }
                    (3, 3) => {
                        ui.heading("Programmieren in Equinox");
                        ui.label("Der Coding-Arbeitsbereich verwendet Equinox Script (.eqx), eine kleine Sprache zur Szenenautomatisierung. Es ist weder Python noch Lua oder eine allgemeine Shell.");
                        ui.label("Ablauf: Coding öffnen, einen Befehl pro Zeile eingeben, Run drücken und Output prüfen. Create Add-on speichert das Skript als wiederverwendbare .eqx-Datei.");
                        ui.monospace("# Objekte erstellen\ncube Starter_Cube\nplane Ground\nsphere Orb\ncylinder Pillar\n\n# Auswählen und transformieren\nselect all\nmove 0 0 1\nscale 1.2 1.2 1.2\nrotate 0 0 45\ncolor 0.8 0.4 0.2\ndelete_selected");
                        ui.label("Befehle: cube NAME, plane NAME, sphere NAME, cylinder NAME, select all, select none, move X Y Z, scale X Y Z, rotate X Y Z (Grad), color R G B (0..1), delete_selected. # beginnt Kommentare.");
                        ui.label("Vor Transformationen oder Farbänderungen ein Objekt auswählen. Das gesamte Skript wird vor der Ausführung geprüft. Kein Zugriff auf Shell, Dateien oder Netzwerk.");
                    }
                    (0, 4) => {
                        ui.heading("Add-ons and MCP");
                        ui.label(r"Add-ons are .eqx text files stored in %APPDATA%\Equinox\addons. Create them from the Coding workspace or Extensions → Create Add-on. They use the same restricted Equinox Script language.");
                        ui.monospace("# example_addon.eqx\ncube Generated_Prop\nselect all\nmove 0 0 0.5");
                        ui.label("Add-ons are scripts, not native DLLs. They cannot call arbitrary Rust APIs, access the shell, network or arbitrary files.");
                        ui.separator();
                        ui.label("Equinox MCP is a separate stdio server. It exposes tools for creating OBJ files, listing the workspace and validating OBJ geometry. It does not control the live editor scene directly.");
                        ui.label("Build: cargo build --release --bin equinox-mcp. See docs/MCP.md for client configuration and security details.");
                    }
                    (1, 4) => {
                        ui.heading("Дополнения и MCP");
                        ui.label(r"Дополнения — текстовые файлы .eqx в %APPDATA%\Equinox\addons. Создавайте их в Coding или через Extensions → Create Add-on. Используется тот же ограниченный язык Equinox Script.");
                        ui.monospace("# example_addon.eqx\ncube Generated_Prop\nselect all\nmove 0 0 0.5");
                        ui.label("Дополнения являются сценариями, а не DLL. У них нет доступа к оболочке, сети и произвольным файлам.");
                        ui.separator();
                        ui.label("Equinox MCP — отдельный stdio-сервер. Он умеет создавать OBJ, показывать файлы рабочей папки и проверять геометрию OBJ. Он пока не управляет открытой сценой редактора.");
                        ui.label("Сборка: cargo build --release --bin equinox-mcp. Подробности — docs/MCP.md.");
                    }
                    (2, 4) => {
                        ui.heading("Complementos y MCP");
                        ui.label(r"Los complementos son archivos de texto .eqx guardados en %APPDATA%\Equinox\addons. Créelos desde Coding o Extensions → Create Add-on.");
                        ui.monospace("# example_addon.eqx\ncube Generated_Prop\nselect all\nmove 0 0 0.5");
                        ui.label("Son scripts, no DLL nativas; no pueden acceder a shell, red ni archivos arbitrarios.");
                        ui.label("Equinox MCP es un servidor stdio independiente para crear OBJ, listar el espacio de trabajo y validar geometría OBJ. Todavía no controla la escena abierta. Consulte docs/MCP.md.");
                    }
                    (3, 4) => {
                        ui.heading("Add-ons und MCP");
                        ui.label(r"Add-ons sind .eqx-Textdateien in %APPDATA%\Equinox\addons. Erstelle sie in Coding oder über Extensions → Create Add-on.");
                        ui.monospace("# example_addon.eqx\ncube Generated_Prop\nselect all\nmove 0 0 0.5");
                        ui.label("Add-ons sind Skripte, keine nativen DLLs. Kein Zugriff auf Shell, Netzwerk oder beliebige Dateien.");
                        ui.label("Equinox MCP ist ein separater stdio-Server zum Erstellen, Auflisten und Prüfen von OBJ-Dateien. Er steuert die geöffnete Szene noch nicht. Siehe docs/MCP.md.");
                    }
                    (0, 5) => {
                        ui.heading("Rendering and Baking");
                        ui.label("Rendering provides the real-time Cinematic raster preview with a directional sun and point lights. It is not a path tracer.");
                        ui.label("Add lights from Add → Light. Adjust color, range and power in the Shading or Rendering workspace sidebar.");
                        ui.label("Baking exports a PNG using the active object's UV projection, base color and optional simple diffuse lighting. Cast shadows, ambient occlusion and indirect bounce are not calculated yet.");
                    }
                    (1, 5) => {
                        ui.heading("Рендеринг и запекание");
                        ui.label("Rendering показывает быстрый растровый Cinematic-предпросмотр с направленным солнцем и точечными источниками. Это не path tracing.");
                        ui.label("Добавляйте источники через Add → Light. Цвет, радиус и мощность настраиваются в боковой панели Shading или Rendering.");
                        ui.label("Baking сохраняет PNG по UV-развёртке активного объекта, с базовым цветом и простым диффузным освещением. Тени, AO и непрямой свет пока не рассчитываются.");
                    }
                    (2, 5) => {
                        ui.heading("Renderizado y horneado");
                        ui.label("Rendering muestra una vista rasterizada Cinematic en tiempo real con sol direccional y luces puntuales. No es un trazador de rutas.");
                        ui.label("Añade luces desde Add → Light y ajusta color, alcance e intensidad en la barra lateral.");
                        ui.label("Baking exporta un PNG usando las UV, el color base y una iluminación difusa sencilla. Aún no calcula sombras, oclusión ambiental ni rebote indirecto.");
                    }
                    (3, 5) => {
                        ui.heading("Rendering und Baking");
                        ui.label("Rendering zeigt eine schnelle Cinematic-Rastervorschau mit gerichtetem Sonnenlicht und Punktlichtern. Es ist kein Path-Tracer.");
                        ui.label("Lichter über Add → Light hinzufügen und Farbe, Reichweite und Leistung in der Seitenleiste anpassen.");
                        ui.label("Baking exportiert ein PNG anhand der UV-Projektion, Grundfarbe und einfacher diffuser Beleuchtung. Schatten, AO und indirektes Licht werden noch nicht berechnet.");
                    }
                    _ => {}
                }
            });
        // Keep documentation open when the user clicks its launcher in the
        // menu bar. A same-frame outside-click test would mistake that launch
        // click for a dismissal click because the new window is centered.
        self.show_docs = open;
    }
}
