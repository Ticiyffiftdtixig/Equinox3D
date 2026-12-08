//! 3D viewport: navigation (mouse / touchpad), picking, selection and modal operators.
use crate::camera::{ray_tri, Viewport};
use crate::mesh::*;
use crate::*;
use eframe::egui::{self, Color32, Key, Modifiers, PointerButton, Stroke};
use glam::{Mat3, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Grab, Rotate, Scale, Extrude, Inset, LoopCut, Knife, Delete, Fill, MergeCenter, MergeDist,
    Flip, Recalc, Triangulate, SelectAll, SelectNone, SelectInvert, SelectLinked, Duplicate,
    FrameAll, FrameSel, Undo, Redo, ToggleEdit, AddMenu, CycleShading, ToggleXray, ToggleOrtho,
    ViewFront, ViewBack, ViewRight, ViewLeft, ViewTop, ViewBottom,
}

pub struct VCtx {
    pub vp: Viewport,
    pub view: Mat4,
    pub mouse: V2,
    pub rect: egui::Rect,
}

#[derive(Clone, Copy)]
enum ShadowSource {
    Directional(Vec3),
    Point(Vec3),
}

enum Pick {
    None,
    Vert(u32),
    Edge(Edge),
    Face(usize),
}

enum XfKind {
    Move(Vec3),
    Rot(Quat),
    Scale { f: f32, axis: Option<Vec3>, exclude: bool },
}

fn xf_point(k: &XfKind, pivot: Vec3, p: Vec3) -> Vec3 {
    match k {
        XfKind::Move(m) => p + *m,
        XfKind::Rot(q) => pivot + *q * (p - pivot),
        XfKind::Scale { f, axis, exclude } => {
            let q = p - pivot;
            match axis {
                None => pivot + q * *f,
                Some(d) => {
                    let along = *d * q.dot(*d);
                    let perp = q - along;
                    if *exclude { pivot + perp * *f + along } else { pivot + along * *f + perp }
                }
            }
        }
    }
}

fn unit_axis(i: usize) -> Vec3 {
    match i { 0 => Vec3::X, 1 => Vec3::Y, _ => Vec3::Z }
}

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_squared();
    let t = if l2 < 1e-9 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

fn v2(p: egui::Pos2) -> V2 {
    V2::new(p.x, p.y)
}
fn p2(v: V2) -> egui::Pos2 {
    egui::pos2(v.x, v.y)
}

fn gizmo_center(rect: egui::Rect) -> V2 {
    V2::new(rect.right() - 70.0, rect.top() + 80.0)
}

impl App {
    fn make_cx(&self, rect: egui::Rect, mouse: V2) -> VCtx {
        let view = self.cam.view();
        let proj = self.cam.proj(rect.width() / rect.height().max(1.0));
        VCtx { vp: Viewport { min: V2::new(rect.min.x, rect.min.y), size: V2::new(rect.width(), rect.height()), vp: proj * view }, view, mouse, rect }
    }

    pub fn viewport_ui(&mut self, ui: &mut egui::Ui) {
        let mapping_before = self.texture_mapping;
        self.header(ui);
        match self.workspace {
            Workspace::Viewport => self.viewport_canvas(ui),
            Workspace::Shading => self.shading_workspace(ui),
            Workspace::Texture => self.texture_workspace(ui),
            Workspace::Rendering => self.rendering_workspace(ui),
            Workspace::Baking => self.baking_workspace(ui),
            Workspace::Scripting => self.scripting_workspace(ui),
        }
        // Mapping can be changed from the Texture and Shading workspaces too.
        if mapping_before != self.texture_mapping {
            for object in &mut self.objs { object.rev_geo += 1; }
        }
    }

    fn viewport_canvas(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        self.vp_size = rect.size();
        let ctx = ui.ctx().clone();
        let mouse_e = ctx.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)).unwrap_or(rect.center());

        // Keep the context menu independent from the mesh hover test so it remains open
        // while the pointer travels from the mesh to the popup itself.
        let secondary_click = ctx.input(|i| i.pointer.button_clicked(PointerButton::Secondary));
        if secondary_click {
            if let Some(pointer) = ctx.input(|i| i.pointer.interact_pos()).filter(|p| rect.contains(*p)) {
                let hit_cx = self.make_cx(rect, v2(pointer));
                if let Some(index) = self.selected_object_at(&hit_cx) {
                    self.active = Some(index);
                    for (object_index, object) in self.objs.iter_mut().enumerate() { object.selected = object_index == index; }
                    self.show_context_menu = true;
                    self.context_menu_pos = Some(pointer);
                }
            }
        }

        self.navigate(ui, &resp, rect);
        let cx = self.make_cx(rect, v2(mouse_e));
        let acts: Vec<Action> = std::mem::take(&mut self.pending);
        for a in acts { self.run_action(&cx, a); }
        self.handle_input(ui, &resp, &cx);


        // fresh context after any camera / modal changes
        let cx = self.make_cx(rect, v2(mouse_e));
        self.sync_gpu();
        let painter = ui.painter_at(rect);
        let bg = if self.settings.ui_mode == UiMode::Dark {
            [32, 36, 41]
        } else if self.settings.classic_ui {
            let base = 222.0 + self.settings.classic_brightness * 55.0;
            let warm = self.settings.classic_warmth * 12.0;
            [(base + warm).clamp(0.0,255.0) as u8, base.clamp(0.0,255.0) as u8, (base - warm).clamp(0.0,255.0) as u8]
        } else {
            [235, 239, 243]
        };
        painter.rect_filled(rect, 0.0, Color32::from_rgb(bg[0], bg[1], bg[2]));
        self.paint_ground_shadows(&painter, &cx);
        let edit = self.mode == Mode::Edit;
        let items: Vec<render::Item> = self.objs.iter().enumerate().filter(|(_, o)| o.visible).map(|(i, o)| render::Item {
            id: o.id, model: o.matrix(), color: o.color, selected: o.selected,
            active: Some(i) == self.active, editing: edit && Some(i) == self.active && self.view.overlays,
        }).collect();
        let fr = render::Frame {
            view: cx.view, proj: self.cam.proj(rect.width() / rect.height().max(1.0)), items,
            shading: match self.view.shading { Shading::Wire => 0, Shading::Solid => 1, Shading::Textured => 2 },
            shader: self.view.shader as i32,
            // The legacy viewport sun is used only when the scene has no Sun object.
            // Hiding or disabling a scene Sun must not silently reactivate the fallback.
            sun_dir: self.lights.iter().find(|light| light.kind == LightKind::Sun)
                .map(|light| if light.visible { (light.rotation * Vec3::Z).to_array() } else { Vec3::Z.to_array() })
                .unwrap_or(self.view.sun_direction.to_array()),
            sun_intensity: self.lights.iter().find(|light| light.kind == LightKind::Sun)
                .map(|light| if light.visible { light.intensity } else { 0.0 })
                .unwrap_or(self.view.sun_intensity),
            ambient_strength: self.view.ambient_strength,
            point_lights: self.lights.iter().filter(|light| light.visible && light.kind != LightKind::Sun).take(4).map(|light| {
                let p = cx.view.transform_point3(light.position);
                render::PointLight { position_view: p.to_array(), color: light.color, intensity: light.intensity, range: light.range }
            }).collect(),
            xray: self.view.xray, overlays: self.view.overlays,
            backcull: self.view.backcull, wire_overlay: self.settings.wire_on_solid, grid: self.view.grid,
        };
        let gpu = self.gpu.clone();
        let aspect = rect.width() / rect.height().max(1.0);
        painter.add(egui::PaintCallback { rect, callback: std::sync::Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, p| {
            gpu.lock().unwrap().draw(p.gl(), &fr, aspect);
        })) });
        self.paint_overlays(&painter, &cx);
        self.view_projection_switch(&ctx, rect);
        self.paint_light_handles(&painter, &cx);
        self.paint_scene_camera(&painter, &cx);

        if self.show_context_menu {
            if let Some(position) = self.context_menu_pos {
                let mut close_from_item = false;
                let popup = egui::Area::new(egui::Id::new("equinox_mesh_context_popup"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(position)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            close_from_item = self.mesh_context_menu(ui);
                        });
                    });
                let clicked_outside = ctx.input(|i| {
                    i.pointer.button_clicked(PointerButton::Primary)
                        && i.pointer.interact_pos().map_or(false, |p| !popup.response.rect.contains(p))
                });
                if close_from_item || clicked_outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.show_context_menu = false;
                    self.context_menu_pos = None;
                }
            } else {
                self.show_context_menu = false;
            }
        }
    }

    fn selected_object_at(&self, cx: &VCtx) -> Option<usize> {
        let (ro, rd) = cx.vp.ray(cx.mouse);
        let mut best: Option<(f32, usize)> = None;
        for (i, o) in self.objs.iter().enumerate() {
            if !o.visible { continue; }
            let inv = o.matrix().inverse();
            let (lo, ld) = (inv.transform_point3(ro), inv.transform_vector3(rd));
            for f in &o.mesh.faces {
                if f.len() < 3 { continue; }
                for j in 1..f.len()-1 {
                    if let Some(t) = ray_tri(lo, ld, o.mesh.verts[f[0] as usize], o.mesh.verts[f[j] as usize], o.mesh.verts[f[j+1] as usize]) {
                        if best.map_or(true, |v| t < v.0) { best = Some((t, i)); }
                    }
                }
            }
        }
        best.map(|v| v.1)
    }

    fn mesh_context_menu(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        ui.set_min_width(190.0);
        ui.label(egui::RichText::new("Equinox · Context").strong());
        ui.separator();
        if self.mode == Mode::Object {
            if ui.button("Rename…").clicked() {
                if let Some(i) = self.active { self.rename_buffer = self.objs[i].name.clone(); self.show_rename = true; }
                close = true;
            }
            if ui.button("Shade Smooth").clicked() {
                if let Some(i) = self.active { self.push_undo(); self.objs[i].smooth = true; self.objs[i].touch(); }
                close = true;
            }
            if ui.button("Shade Flat").clicked() {
                if let Some(i) = self.active { self.push_undo(); self.objs[i].smooth = false; self.objs[i].touch(); }
                close = true;
            }
            if ui.button("Duplicate  ·  Shift+D").clicked() { self.pending.push(Action::Duplicate); close = true; }
            if ui.button("Frame Selected  ·  NumPad .").clicked() { self.pending.push(Action::FrameSel); close = true; }
            ui.separator();
            if ui.button(egui::RichText::new("Delete  ·  X").color(Color32::from_rgb(196, 83, 95))).clicked() { self.pending.push(Action::Delete); close = true; }
        } else {
            for (label, action) in [
                ("Extrude  ·  E", Action::Extrude), ("Inset Faces  ·  I", Action::Inset),
                ("Loop Cut  ·  Ctrl+R", Action::LoopCut), ("Knife  ·  K", Action::Knife),
                ("Fill  ·  F", Action::Fill), ("Merge at Center  ·  M", Action::MergeCenter),
                ("Merge by Distance  ·  Alt+M", Action::MergeDist), ("Recalculate Normals  ·  Shift+N", Action::Recalc),
            ] {
                if ui.button(label).clicked() { self.pending.push(action); close = true; }
            }
            ui.separator();
            if ui.button("Select All  ·  A").clicked() { self.pending.push(Action::SelectAll); close = true; }
            if ui.button(egui::RichText::new("Delete  ·  X").color(Color32::from_rgb(196,83,95))).clicked() { self.pending.push(Action::Delete); close = true; }
        }
        close
    }

    fn view_projection_switch(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        let pos = egui::pos2(rect.right() - 112.0, rect.top() + 132.0);
        egui::Area::new(egui::Id::new("view_projection_switch"))
            .order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(self.cam.ortho, "2D").on_hover_text("Orthographic view").clicked() { self.cam.ortho = true; }
                        if ui.selectable_label(!self.cam.ortho, "3D").on_hover_text("Perspective view").clicked() { self.cam.ortho = false; }
                    });
                });
            });
    }

    fn texture_workspace(&mut self, ui: &mut egui::Ui) {
        self.view.shading = Shading::Textured;
        let available = ui.available_size();
        let left_w = (available.x * 0.38).clamp(270.0, 480.0).min((available.x - 340.0).max(230.0));
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, available.y), egui::Layout::top_down(egui::Align::Min), |left| self.uv_editor(left));
            ui.separator();
            ui.allocate_ui_with_layout(egui::vec2((available.x-left_w-10.0).max(300.0), available.y), egui::Layout::top_down(egui::Align::Min), |right| {
                right.horizontal(|ui| {
                    ui.label(egui::RichText::new("3D MATERIAL PREVIEW").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("UV Settings (U)").clicked() { self.show_uv_menu = true; }
                    });
                });
                self.viewport_canvas(right);
            });
        });
    }

    fn uv_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("UV / TEXTURE EDITOR").strong());
            if ui.small_button("U · Projection").clicked() { self.show_uv_menu = true; }
        });
        let active_name = self.active.and_then(|i| self.objs.get(i)).map(|o| o.name.clone()).unwrap_or_else(|| "No object".into());
        ui.label(format!("Object: {active_name}"));
        ui.horizontal(|ui| {
            ui.label("Mapping");
            egui::ComboBox::from_id_salt("uv_auto_mapping_inline")
                .selected_text(self.texture_mapping.name()).show_ui(ui, |ui| {
                    for map in TextureMapping::ALL { ui.selectable_value(&mut self.texture_mapping, map, map.name()); }
                });
            if ui.small_button("Smart").on_hover_text("Choose a projection from the mesh proportions").clicked() {
                self.texture_mapping = self.active.and_then(|i| self.objs.get(i)).map(|o| o.mesh.smart_uv_mapping()).unwrap_or(TextureMapping::Box);
                for o in &mut self.objs { o.rev_geo += 1; }
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Browse texture…").on_hover_text("Choose a PNG or JPEG texture using the system file picker").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() {
                    self.texture_status = match self.load_texture_file(&path.to_string_lossy()) { Ok(()) => self.texture_status.clone(), Err(e) => e };
                }
            }
            if !self.texture_path.is_empty() { ui.label(std::path::Path::new(&self.texture_path).file_name().and_then(|n| n.to_str()).unwrap_or("Texture")); }
        });
        if !self.texture_status.is_empty() { ui.label(egui::RichText::new(&self.texture_status).small()); }
        if self.mode == Mode::Edit {
            ui.label(egui::RichText::new("Edit Mode: drag highlighted UV points to move selected corners").small().color(Color32::from_rgb(120, 155, 145)));
        } else {
            ui.label(egui::RichText::new("Switch to Edit Mode to select and move UV corners").small());
        }
        ui.separator();

        // Load a CPU-side preview lazily; GPU material upload remains handled by the renderer.
        if self.texture_preview.is_none() && !self.texture_path.is_empty() {
            if let Ok(image) = image::open(&self.texture_path) {
                let rgba = image.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.texture_preview = Some(ui.ctx().load_texture("equinox_uv_texture_preview", color_image, egui::TextureOptions::LINEAR));
            }
        }

        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let dark = self.settings.ui_mode == UiMode::Dark;
        let bg = if dark { Color32::from_rgb(24, 29, 34) } else { Color32::from_rgb(248, 250, 249) };
        painter.rect_filled(rect, 5.0, bg);
        let side = (rect.width().min(rect.height()) - 28.0).max(40.0);
        let origin = rect.center() - egui::vec2(side * 0.5, side * 0.5);
        let uv_rect = egui::Rect::from_min_size(origin, egui::vec2(side, side));
        if let Some(texture) = &self.texture_preview {
            painter.image(texture.id(), uv_rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        let grid_col = if dark { Color32::from_gray(76) } else { Color32::from_gray(190) };
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            painter.line_segment([egui::pos2(origin.x+t*side,origin.y),egui::pos2(origin.x+t*side,origin.y+side)],Stroke::new(0.7_f32,grid_col));
            painter.line_segment([egui::pos2(origin.x,origin.y+t*side),egui::pos2(origin.x+side,origin.y+t*side)],Stroke::new(0.7_f32,grid_col));
        }
        painter.rect_stroke(uv_rect, 0.0, Stroke::new(1.5_f32, Color32::from_rgb(116, 159, 146)));
        let uv_point = |uv: Vec2| egui::pos2(origin.x + uv.x * side, origin.y + (1.0 - uv.y) * side);

        let mut drag_start_targets: Vec<(usize, usize, Vec2)> = Vec::new();
        if let Some(i) = self.active.filter(|&i| i < self.objs.len()) {
            let object = &self.objs[i];
            let mesh = &object.mesh;
            let accent = self.settings.custom_accent;
            let base_col = Color32::from_rgb(accent[0], accent[1], accent[2]);
            let edit = self.mode == Mode::Edit;
            let mut all_corners: Vec<(usize, usize, u32, Vec2, egui::Pos2)> = Vec::new();
            for (fi, face) in mesh.faces.iter().enumerate() {
                let uvs = mesh.face_uvs_with_offsets(fi, self.texture_mapping, &object.uv_offsets);
                let points: Vec<egui::Pos2> = uvs.iter().copied().map(uv_point).collect();
                if points.len() < 3 { continue; }
                let face_selected = edit && object.sel.f.get(fi).copied().unwrap_or(false);
                if face_selected {
                    painter.add(egui::Shape::convex_polygon(points.clone(), Color32::from_rgba_unmultiplied(255, 174, 75, 46), Stroke::new(0.8_f32, Color32::from_rgb(230, 155, 67))));
                }
                for corner in 0..face.len() {
                    let next = (corner + 1) % face.len();
                    let a = face[corner];
                    let b = face[next];
                    let edge_selected = edit && object.sel.e.contains(&ekey(a, b));
                    let color = if edge_selected { Color32::from_rgb(255, 196, 92) } else if face_selected { Color32::from_rgb(235, 150, 62) } else { base_col };
                    painter.line_segment([points[corner], points[next]], Stroke::new(if edge_selected { 2.6_f32 } else { 1.25_f32 }, color));
                    all_corners.push((fi, corner, a, uvs[corner], points[corner]));
                    if edit && object.sel.v.get(a as usize).copied().unwrap_or(false) {
                        painter.rect_filled(egui::Rect::from_center_size(points[corner], egui::vec2(7.0, 7.0)), 1.5, Color32::from_rgb(255, 211, 126));
                        painter.rect_stroke(egui::Rect::from_center_size(points[corner], egui::vec2(7.0, 7.0)), 1.5, Stroke::new(0.8_f32, Color32::from_rgb(69, 57, 45)));
                    }
                }
            }

            // Select the UV component under the pointer and prepare all affected face corners.
            if edit && response.drag_started_by(PointerButton::Primary) {
                if let Some(pointer) = response.interact_pointer_pos() {
                    match self.sel_mode {
                        SelMode::Vert => {
                            if let Some((_, _, vertex, _, _)) = all_corners.iter()
                                .filter(|(_, _, v, _, _)| object.sel.v.get(*v as usize).copied().unwrap_or(false))
                                .min_by(|a, b| a.4.distance(pointer).partial_cmp(&b.4.distance(pointer)).unwrap_or(std::cmp::Ordering::Equal))
                                .filter(|entry| entry.4.distance(pointer) < 14.0) {
                                for (fi, ci, v, _, _) in &all_corners { if v == vertex { drag_start_targets.push((*fi, *ci, object.uv_offsets.get(*fi).and_then(|x| x.get(*ci)).copied().unwrap_or(Vec2::ZERO))); } }
                            }
                        }
                        SelMode::Edge => {
                            let mut best: Option<(f32, u32, u32)> = None;
                            for (fi, face) in mesh.faces.iter().enumerate() {
                                for c in 0..face.len() {
                                    let a = face[c]; let b = face[(c + 1) % face.len()];
                                    if !object.sel.e.contains(&ekey(a, b)) { continue; }
                                    let uvs = mesh.face_uvs_with_offsets(fi, self.texture_mapping, &object.uv_offsets);
                                    let dist = seg_dist(v2(pointer), v2(uv_point(uvs[c])), v2(uv_point(uvs[(c + 1) % face.len()])));
                                    if dist < best.map(|x| x.0).unwrap_or(f32::MAX) { best = Some((dist, a, b)); }
                                }
                            }
                            if let Some((_dist, a, b)) = best.filter(|x| x.0 < 14.0) {
                                for (fi, ci, v, _, _) in &all_corners { if *v == a || *v == b { drag_start_targets.push((*fi, *ci, object.uv_offsets.get(*fi).and_then(|x| x.get(*ci)).copied().unwrap_or(Vec2::ZERO))); } }
                            }
                        }
                        SelMode::Face => {
                            let mut best: Option<(f32, usize)> = None;
                            for fi in 0..mesh.faces.len() {
                                if !object.sel.f.get(fi).copied().unwrap_or(false) { continue; }
                                let uvs = mesh.face_uvs_with_offsets(fi, self.texture_mapping, &object.uv_offsets);
                                for c in 0..uvs.len() {
                                    let d = pointer.distance(uv_point(uvs[c]));
                                    if d < best.map(|x| x.0).unwrap_or(f32::MAX) { best = Some((d, fi)); }
                                }
                            }
                            if let Some((_dist, fi)) = best.filter(|x| x.0 < 18.0) {
                                for (ci, _) in mesh.faces[fi].iter().enumerate() { drag_start_targets.push((fi, ci, object.uv_offsets.get(fi).and_then(|x| x.get(ci)).copied().unwrap_or(Vec2::ZERO))); }
                            }
                        }
                    }
                }
            }
        }

        if !drag_start_targets.is_empty() {
            if let Some(pointer) = response.interact_pointer_pos() {
                self.uv_drag = Some((v2(pointer), drag_start_targets));
            }
        }
        if response.dragged_by(PointerButton::Primary) {
            if let (Some(i), Some((start_pointer, targets)), Some(pointer)) = (
                self.active.filter(|&i| i < self.objs.len()),
                self.uv_drag.clone(),
                response.interact_pointer_pos(),
            ) {
                // Use total pointer displacement from the drag start. drag_delta() is
                // frame-relative and would otherwise make UVs jump back each frame.
                let delta = v2(pointer) - start_pointer;
                let uv_delta = Vec2::new(delta.x / side, -delta.y / side);
                let object = &mut self.objs[i];
                for (fi, ci, original) in targets {
                    if let Some(offset) = object.uv_offsets.get_mut(fi).and_then(|face| face.get_mut(ci)) {
                        *offset = original + uv_delta;
                    }
                }
                object.rev_geo += 1;
            }
        }
        if response.drag_stopped_by(PointerButton::Primary) { self.uv_drag = None; }

        painter.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, self.texture_mapping.name(), egui::FontId::proportional(12.0), if dark { Color32::WHITE } else { Color32::DARK_GRAY });
        if self.texture_preview.is_none() {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "Load a PNG / JPG texture", egui::FontId::proportional(13.0), if dark { Color32::LIGHT_GRAY } else { Color32::DARK_GRAY });
        }
    }

    fn shading_workspace(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("SHADING STUDIO").strong());
            ui.label("Material and lighting preview");
            if ui.button("Open Texture Workspace").clicked() { self.workspace = Workspace::Texture; self.view.shading = Shading::Textured; }
        });
        ui.separator();
        self.viewport_canvas(ui);
    }

    fn rendering_workspace(&mut self, ui: &mut egui::Ui) {
        self.view.shader = ShaderKind::Cinematic;
        self.view.shading = Shading::Textured;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("RENDERING").strong());
            ui.label("Real-time cinematic preview · configure sun and point lights in the left panel");
            if ui.button("Open Baking").clicked() { self.workspace = Workspace::Baking; }
        });
        ui.separator();
        self.viewport_canvas(ui);
    }

    fn baking_workspace(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("TEXTURE BAKING").strong());
            ui.label("Select an object, set bake options in the left panel and export a PNG.");
        });
        ui.separator();
        self.viewport_canvas(ui);
    }

    fn scripting_workspace(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("EQUINOX SCRIPT").strong());
            ui.weak("Scene automation · .eqx · no shell or arbitrary file access");
            if ui.button("Run Script  ▶").clicked() {
                let source = self.script_text.clone();
                self.run_script_source(&source, "Script Editor");
            }
            if ui.button("Create Add-on…").clicked() { self.create_addon_dialog(); }
            if ui.button("Documentation").clicked() { self.request_documentation(ui.ctx(), Some(3)); }
        });
        ui.separator();
        ui.label("Script Editor");
        let editor_height = (ui.available_height() - 132.0).max(180.0);
        ui.add_sized(
            egui::vec2(ui.available_width(), editor_height),
            egui::TextEdit::multiline(&mut self.script_text)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(28),
        );
        ui.horizontal(|ui| {
            if ui.button("Run  ▶").clicked() {
                let source = self.script_text.clone();
                self.run_script_source(&source, "Script Editor");
            }
            if ui.button("Open Add-ons Folder").clicked() { Self::open_addon_folder(); }
            if ui.button("Coding Guide").clicked() { self.request_documentation(ui.ctx(), Some(3)); }
        });
        egui::CollapsingHeader::new("Output").default_open(true).show(ui, |ui| {
            ui.label(if self.script_output.is_empty() { "Ready. Run a script to see its result here." } else { self.script_output.as_str() });
        });
        egui::CollapsingHeader::new("Command Reference").default_open(false).show(ui, |ui| {
            ui.monospace("# Objects\ncube NAME\nplane NAME\nsphere NAME\ncylinder NAME\n\n# Selection\nselect all\nselect none\n\n# Transform selected objects\nmove X Y Z\nscale X Y Z\nrotate X Y Z  # degrees\ncolor R G B   # values from 0 to 1\n\n# Delete selected objects\ndelete_selected");
            ui.weak("One command per line. Lines starting with # are comments. Scripts are validated before any scene changes are applied.");
        });
    }

    fn select_scene_handle(&mut self, cx: &VCtx) -> bool {
        let mut nearest: Option<(f32, usize)> = None;
        for (index, light) in self.lights.iter().enumerate().filter(|(_, l)| l.visible) {
            if let Some(screen) = cx.vp.project(light.position) {
                let distance = screen.distance(cx.mouse);
                if distance < 18.0 && nearest.map_or(true, |v| distance < v.0) { nearest = Some((distance, index)); }
            }
        }
        if let Some((_, index)) = nearest { self.select_light(index); return true; }
        if self.scene_camera.visible {
            if let Some(screen) = cx.vp.project(self.scene_camera.position) {
                if screen.distance(cx.mouse) < 22.0 { self.select_scene_camera(); return true; }
            }
        }
        false
    }

    fn paint_scene_camera(&self, painter: &egui::Painter, cx: &VCtx) {
        if !self.scene_camera.visible { return; }
        if let Some(screen) = cx.vp.project(self.scene_camera.position) {
            let origin = p2(screen);
            let rotation = self.scene_camera.rotation;
            let forward = rotation * -Vec3::Z;
            let right = rotation * Vec3::X * 0.28;
            let up = rotation * Vec3::Y * 0.20;
            let frame_center = self.scene_camera.position + forward * 0.9;
            let corners = [
                frame_center - right - up,
                frame_center + right - up,
                frame_center + right + up,
                frame_center - right + up,
            ];
            let tint = if self.camera_selected { Color32::from_rgb(255, 190, 75) } else { Color32::from_rgb(90, 150, 210) };
            painter.circle_filled(origin, if self.camera_selected { 6.0 } else { 4.5 }, tint);
            if self.camera_selected { painter.circle_stroke(origin, 15.0, Stroke::new(2.0, tint)); }
            let projected: Option<Vec<egui::Pos2>> = corners.iter().map(|corner| cx.vp.project(*corner).map(p2)).collect();
            if let Some(points) = projected {
                for index in 0..4 {
                    painter.line_segment([origin, points[index]], Stroke::new(1.8, tint));
                    painter.line_segment([points[index], points[(index + 1) % 4]], Stroke::new(1.8, tint));
                }
            } else {
                let tip = cx.vp.project(self.scene_camera.position + forward * 0.85).map(p2).unwrap_or(origin);
                painter.line_segment([origin, tip], Stroke::new(2.2, tint));
            }
            painter.text(origin + egui::vec2(14.0, -13.0), egui::Align2::LEFT_CENTER, &self.scene_camera.name, egui::FontId::proportional(11.0), tint);
        }
    }

    fn paint_ground_shadows(&self, painter: &egui::Painter, cx: &VCtx) {
        if !self.view.ground_shadows || self.view.shading == Shading::Wire { return; }

        // The current renderer has no shadow maps. Preview one enabled scene light
        // (or the legacy viewport sun when the scene has no light objects) onto Z=0.
        let selected_source = self.selected_light
            .and_then(|index| self.lights.get(index))
            .filter(|light| light.visible && light.cast_shadows && light.intensity > 0.001);
        let scene_source = selected_source
            .or_else(|| self.lights.iter().find(|light| light.visible && light.cast_shadows && light.intensity > 0.001 && light.kind == LightKind::Sun))
            .or_else(|| self.lights.iter().find(|light| light.visible && light.cast_shadows && light.intensity > 0.001));
        let source = if self.lights.is_empty() && self.view.sun_intensity > 0.001 {
            Some(ShadowSource::Directional(self.view.sun_direction))
        } else {
            scene_source.map(|light| {
                if light.kind == LightKind::Sun {
                    ShadowSource::Directional(light.rotation * Vec3::Z)
                } else {
                    ShadowSource::Point(light.position)
                }
            })
        };
        let Some(source) = source else { return; };

        for object in self.objs.iter().filter(|o| o.visible) {
            for face in &object.mesh.faces {
                if face.len() < 3 { continue; }
                for tri in 1..face.len() - 1 {
                    let ids = [face[0], face[tri], face[tri + 1]];
                    let mut points = Vec::with_capacity(3);
                    for id in ids {
                        let world = object.matrix().transform_point3(object.mesh.verts[id as usize]);
                        let ray = match source {
                            ShadowSource::Directional(direction) => -direction.normalize_or_zero(),
                            ShadowSource::Point(position) => (world - position).normalize_or_zero(),
                        };
                        if ray.z.abs() < 0.025 { points.clear(); break; }
                        let t = -world.z / ray.z;
                        if t < 0.0 || t > 100.0 { points.clear(); break; }
                        let projected = world + ray * t + Vec3::new(0.0, 0.0, 0.003);
                        if let Some(screen) = cx.vp.project(projected) { points.push(p2(screen)); } else { points.clear(); break; }
                    }
                    if points.len() == 3 {
                        painter.add(egui::Shape::convex_polygon(points, Color32::from_black_alpha((self.view.shadow_strength.clamp(0.0, 1.0) * 90.0) as u8), Stroke::NONE));
                    }
                }
            }
        }
    }

    fn paint_light_handles(&self, painter: &egui::Painter, cx: &VCtx) {
        for (index, light) in self.lights.iter().enumerate().filter(|(_, l)| l.visible) {
            if let Some(pos) = cx.vp.project(light.position) {
                let color = Color32::from_rgb((light.color[0]*255.0).clamp(0.0,255.0) as u8, (light.color[1]*255.0).clamp(0.0,255.0) as u8, (light.color[2]*255.0).clamp(0.0,255.0) as u8);
                let center = p2(pos);
                if self.selected_light == Some(index) { painter.circle_stroke(center, 16.0, Stroke::new(2.5, Color32::from_rgb(255, 190, 75))); }
                match light.kind {
                    LightKind::Sun => {
                        painter.circle_stroke(center, 9.0, Stroke::new(2.0, color));
                        for i in 0..8 { let a = i as f32 * std::f32::consts::TAU / 8.0; let d = egui::vec2(a.cos(), a.sin()); painter.line_segment([center + d * 12.0, center + d * 17.0], Stroke::new(1.6, color)); }
                    }
                    LightKind::Area => { painter.rect_stroke(egui::Rect::from_center_size(center, egui::vec2(17.0,17.0)), 2.0, Stroke::new(2.0, color)); }
                    LightKind::Spot => { painter.circle_stroke(center, 8.0, Stroke::new(2.0, color)); painter.line_segment([center, center + egui::vec2(13.0, -9.0)], Stroke::new(2.0, color)); }
                    LightKind::Point => { painter.circle_filled(center, 7.0, color); painter.circle_stroke(center, 10.0, Stroke::new(1.5, Color32::from_gray(45))); }
                }
                painter.text(center + egui::vec2(13.0, -11.0), egui::Align2::LEFT_CENTER, &light.name, egui::FontId::proportional(11.0), color);
            }
        }
    }

    // ------------------------------------------------------------ navigation
    fn navigate(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: egui::Rect) {
        let s = self.settings.clone();
        let h = rect.height();
        let (alt, shift, ctrl, scroll, zoom) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift, i.modifiers.command, i.smooth_scroll_delta, i.zoom_delta()));
        let d = resp.drag_delta();
        let nav_drag = resp.dragged_by(PointerButton::Middle) || (resp.dragged_by(PointerButton::Primary) && alt);
        if nav_drag {
            if shift {
                self.cam.pan(d.x * s.pan_sens, d.y * s.pan_sens, h);
            } else if ctrl {
                let f = (-d.y * 0.01 * s.zoom_sens).exp();
                self.cam.zoom(f);
            } else {
                self.cam.orbit(d.x * 0.008 * s.orbit_sens, d.y * 0.008 * s.orbit_sens);
            }
        }
        if resp.hovered() && !matches!(self.modal, Modal::LoopCut { .. }) {
            if zoom != 1.0 {
                self.cam.zoom(zoom.powf(s.zoom_sens));
            }
            if scroll != egui::Vec2::ZERO {
                match s.input {
                    InputMode::Mouse => {
                        if shift {
                            self.cam.pan(0.0, scroll.y * 0.5 * s.pan_sens, h);
                        } else {
                            let sign = if s.invert_zoom { -1.0 } else { 1.0 };
                            self.cam.zoom((scroll.y * 0.0020 * s.zoom_sens * sign).exp());
                        }
                    }
                    InputMode::Touchpad => {
                        if shift {
                            self.cam.pan(scroll.x * s.pan_sens, scroll.y * s.pan_sens, h);
                        } else {
                            self.cam.orbit(scroll.x * 0.006 * s.orbit_sens, scroll.y * 0.006 * s.orbit_sens);
                        }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ input dispatch
    fn handle_input(&mut self, ui: &egui::Ui, resp: &egui::Response, cx: &VCtx) {
        let ctx = ui.ctx().clone();
        let keys: Vec<(Key, Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        let typing = ctx.wants_keyboard_input();
        let (alt, shift, ctrl) = ctx.input(|i| (i.modifiers.alt, i.modifiers.shift, i.modifiers.command));
        let modal_none = matches!(self.modal, Modal::None);
        let active_modal = !modal_none;
        if typing || !(resp.hovered() || active_modal) {
            // still allow modal mouse handling when pointer is elsewhere? no: ignore keyboard only
            if !active_modal {
                return;
            }
        }
        match &self.modal {
            Modal::None => {
                // Transform handles are independent of the small axis-orientation widget.
                if resp.drag_started_by(PointerButton::Primary) && !alt {
                    if let Some(axis) = self.transform_gizmo_hit(cx.mouse, cx) {
                        self.start_transform_from_gizmo(cx, axis, cx.mouse);
                        return;
                    }
                }
                if resp.clicked_by(PointerButton::Primary) {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        if self.gizmo_click(v2(pos), cx.rect) { return; }
                    }
                }
                if resp.drag_started_by(PointerButton::Primary) && !alt {
                    let on_gizmo = (cx.mouse - gizmo_center(cx.rect)).length() < 55.0;
                    if !on_gizmo { self.modal = Modal::BoxSelect { start: cx.mouse }; }
                } else if resp.clicked_by(PointerButton::Primary) && !(typing) {
                    if !self.select_scene_handle(cx) { self.click_select(cx, shift, alt); }
                }
                if !typing {
                    for (k, m) in keys { self.on_key(cx, k, m); }
                }
            }
            Modal::Transform(_) => self.transform_input(&keys, resp, cx),
            Modal::Inset { .. } => self.inset_input(&keys, resp, cx),
            Modal::LoopCut { .. } => self.loopcut_input(ui, &keys, resp, cx),
            Modal::Knife { .. } => self.knife_input(&keys, resp, cx),
            Modal::BoxSelect { .. } => self.boxselect_input(&keys, resp, cx, shift, ctrl),
        }
    }

    fn on_key(&mut self, cx: &VCtx, key: Key, m: Modifiers) {
        if key == Key::U && !m.command && !m.alt {
            self.show_uv_menu = true;
            return;
        }
        let edit = self.mode == Mode::Edit;
        let c = m.command;
        let a = match key {
            Key::Tab => Some(Action::ToggleEdit),
            Key::Num1 if edit => { self.set_sel_mode(SelMode::Vert); None }
            Key::Num2 if edit => { self.set_sel_mode(SelMode::Edge); None }
            Key::Num3 if edit => { self.set_sel_mode(SelMode::Face); None }
            Key::A if m.shift => Some(Action::AddMenu),
            Key::A if m.alt => Some(Action::SelectNone),
            Key::A => Some(Action::SelectAll),
            Key::I if c => Some(Action::SelectInvert),
            Key::I => Some(Action::Inset),
            Key::G => Some(Action::Grab),
            Key::R if c => Some(Action::LoopCut),
            Key::R => Some(Action::Rotate),
            Key::S if !c => Some(Action::Scale),
            Key::E => Some(Action::Extrude),
            Key::X | Key::Delete => Some(Action::Delete),
            Key::F => Some(Action::Fill),
            Key::M if m.alt => Some(Action::MergeDist),
            Key::M => Some(Action::MergeCenter),
            Key::N if m.alt => Some(Action::Flip),
            Key::N if m.shift => Some(Action::Recalc),
            Key::T if c => Some(Action::Triangulate),
            Key::K => Some(Action::Knife),
            Key::L if c => Some(Action::SelectLinked),
            Key::D if m.shift => Some(Action::Duplicate),
            Key::Z if c && m.shift => Some(Action::Redo),
            Key::Z if c => Some(Action::Undo),
            Key::Y if c => Some(Action::Redo),
            Key::Z if m.alt => Some(Action::ToggleXray),
            Key::Z => Some(Action::CycleShading),
            Key::Period => Some(Action::FrameSel),
            Key::Home => Some(Action::FrameAll),
            _ => None,
        };
        let _ = edit;
        if let Some(a) = a {
            self.run_action(cx, a);
        }
    }

    // ------------------------------------------------------------ actions
    pub fn run_action(&mut self, cx: &VCtx, a: Action) {
        use Action::*;
        match a {
            Undo => return self.do_undo(),
            Redo => return self.do_redo(),
            ToggleOrtho => { self.cam.ortho = !self.cam.ortho; return; }
            CycleShading => {
                self.view.shading = match self.view.shading { Shading::Wire => Shading::Solid, Shading::Solid => Shading::Textured, Shading::Textured => Shading::Wire };
                return;
            }
            ToggleXray => { self.view.xray = !self.view.xray; return; }
            AddMenu => { self.add_menu = Some(p2(cx.mouse)); return; }
            ToggleEdit => {
                let m = if self.mode == Mode::Object { Mode::Edit } else { Mode::Object };
                self.set_mode(m);
                return;
            }
            FrameAll => { self.frame(false); return; }
            FrameSel => { self.frame(true); return; }
            ViewFront | ViewBack | ViewRight | ViewLeft | ViewTop | ViewBottom => {
                let (d, yaw) = match a {
                    ViewFront => (Vec3::new(0.0, -1.0, 0.0), None),
                    ViewBack => (Vec3::new(0.0, 1.0, 0.0), None),
                    ViewRight => (Vec3::new(1.0, 0.0, 0.0), None),
                    ViewLeft => (Vec3::new(-1.0, 0.0, 0.0), None),
                    ViewTop => (Vec3::Z, Some(-std::f32::consts::FRAC_PI_2)),
                    _ => (-Vec3::Z, Some(-std::f32::consts::FRAC_PI_2)),
                };
                if let Some(y) = yaw { self.cam.yaw = y; }
                self.cam.look_along(d);
                self.cam.ortho = true;
                return;
            }
            _ => {}
        }
        if self.mode == Mode::Object && (self.selected_light.is_some() || self.camera_selected) {
            match a {
                Grab => self.start_transform(cx, TKind::Grab, None, true, true),
                Rotate => self.start_transform(cx, TKind::Rotate, None, true, true),
                Scale => self.start_transform(cx, TKind::Scale, None, true, true),
                Delete => {
                    self.push_undo();
                    if let Some(index) = self.selected_light.take() {
                        if index < self.lights.len() { self.lights.remove(index); }
                        self.status = "Removed light from scene".into();
                    } else if self.camera_selected {
                        self.scene_camera.visible = false;
                        self.scene_camera.active = false;
                        self.camera_selected = false;
                        self.status = "Scene camera hidden; enable it in the Outliner".into();
                    }
                }
                FrameSel => self.frame(true),
                _ => {}
            }
            return;
        }
        let ai = match self.active.filter(|&i| i < self.objs.len()) {
            Some(i) => i,
            None => {
                if self.mode == Mode::Object && matches!(a, SelectAll | SelectNone | SelectInvert) {
                    for o in &mut self.objs { o.selected = a != SelectNone; }
                }
                return;
            }
        };
        if self.mode == Mode::Object {
            match a {
                Grab => self.start_transform(cx, TKind::Grab, None, true, true),
                Rotate => self.start_transform(cx, TKind::Rotate, None, true, true),
                Scale => self.start_transform(cx, TKind::Scale, None, true, true),
                Delete => {
                    if self.objs.iter().any(|o| o.selected) {
                        self.push_undo();
                        let act_id = self.objs[ai].id;
                        self.objs.retain(|o| !o.selected);
                        self.active = self.objs.iter().position(|o| o.id == act_id).or(if self.objs.is_empty() { None } else { Some(self.objs.len() - 1) });
                    }
                }
                Duplicate => {
                    if self.objs.iter().any(|o| o.selected) {
                        self.push_undo();
                        let mut copies = Vec::new();
                        for o in &mut self.objs {
                            if o.selected {
                                let mut c = o.clone();
                                c.id = self.next_id;
                                self.next_id += 1;
                                c.name = format!("{}.copy", o.name);
                                c.rev_geo = 1;
                                c.rev_ov = 1;
                                o.selected = false;
                                copies.push(c);
                            }
                        }
                        let first = self.objs.len();
                        self.objs.extend(copies);
                        self.active = Some(self.objs.len() - 1).filter(|_| self.objs.len() > first);
                        self.start_transform(cx, TKind::Grab, None, false, true);
                    }
                }
                SelectAll => self.objs.iter_mut().for_each(|o| o.selected = true),
                SelectNone => self.objs.iter_mut().for_each(|o| o.selected = false),
                SelectInvert => self.objs.iter_mut().for_each(|o| o.selected = !o.selected),
                _ => {}
            }
            return;
        }
        // ---- edit mode
        let sm = self.sel_mode;
        match a {
            Grab => self.start_transform(cx, TKind::Grab, None, true, true),
            Rotate => self.start_transform(cx, TKind::Rotate, None, true, true),
            Scale => self.start_transform(cx, TKind::Scale, None, true, true),
            Extrude => {
                self.push_undo();
                let o = &mut self.objs[ai];
                match ops::extrude(&mut o.mesh, &mut o.sel) {
                    Some(dir) => {
                        o.touch();
                        let nm = Mat3::from_mat4(o.matrix()).inverse().transpose();
                        let wd = (nm * dir).normalize_or_zero();
                        let custom = if wd == Vec3::ZERO { None } else { Some(wd) };
                        self.start_transform(cx, TKind::Grab, custom, false, false);
                    }
                    None => { self.undo.pop(); self.status = "Extrude: select faces or edges first".into(); }
                }
            }
            Inset => {
                let o = &self.objs[ai];
                if o.sel.f.iter().any(|&x| x) {
                    self.push_undo();
                    let o = &self.objs[ai];
                    self.modal = Modal::Inset { base: o.mesh.clone(), base_sel: o.sel.clone(), start: cx.mouse, amount: 0.0 };
                } else {
                    self.status = "Inset: select faces (press 3)".into();
                }
            }
            LoopCut => self.modal = Modal::LoopCut { cuts: 1, hover: None, preview: Vec::new() },
            Knife => self.modal = Modal::Knife { start: None },
            Delete => {
                if self.objs[ai].sel.any() {
                    self.push_undo();
                    let o = &mut self.objs[ai];
                    ops::delete(&mut o.mesh, &mut o.sel, sm);
                    o.touch();
                }
            }
            Fill | MergeCenter | MergeDist | Flip | Recalc | Triangulate => {
                self.push_undo();
                let o = &mut self.objs[ai];
                let ok = match a {
                    Fill => ops::fill(&mut o.mesh, &mut o.sel),
                    MergeCenter => ops::merge_center(&mut o.mesh, &mut o.sel),
                    MergeDist => { let n = ops::merge_by_distance(&mut o.mesh, &mut o.sel, 0.0001); self.status = format!("Removed {} vertices", n); n > 0 }
                    Flip => { ops::flip_normals(&mut o.mesh, &o.sel); true }
                    Recalc => { ops::recalc_normals(&mut o.mesh); true }
                    _ => { ops::triangulate(&mut o.mesh, &mut o.sel); true }
                };
                let o = &mut self.objs[ai];
                if ok { o.touch(); } else { self.undo.pop(); }
            }
            SelectAll => { let o = &mut self.objs[ai]; o.sel.select_all(&o.mesh, sm); o.rev_ov += 1; }
            SelectNone => { let o = &mut self.objs[ai]; o.sel.clear(); o.rev_ov += 1; }
            SelectInvert => { let o = &mut self.objs[ai]; o.sel.invert(&o.mesh, sm); o.rev_ov += 1; }
            SelectLinked => {
                let o = &mut self.objs[ai];
                o.sel.flush(&o.mesh, SelMode::Vert);
                ops::select_linked(&o.mesh, &mut o.sel);
                o.sel.flush(&o.mesh, sm);
                o.rev_ov += 1;
            }
            _ => {}
        }
    }

    fn transform_pivot_world(&self) -> Option<Vec3> {
        if let Some(index) = self.selected_light {
            return self.lights.get(index).filter(|light| light.visible).map(|light| light.position);
        }
        if self.camera_selected && self.scene_camera.visible { return Some(self.scene_camera.position); }
        let ai = self.active?;
        if self.mode == Mode::Edit {
            let o = self.objs.get(ai)?;
            let matrix = o.matrix();
            let mut points = Vec::new();
            for (i, v) in o.mesh.verts.iter().enumerate() {
                if o.sel.v.get(i).copied().unwrap_or(false) { points.push(matrix.transform_point3(*v)); }
            }
            if points.is_empty() { None } else { Some(points.iter().copied().sum::<Vec3>() / points.len() as f32) }
        } else {
            let points: Vec<Vec3> = self.objs.iter().filter(|o| o.selected && o.visible).map(|o| o.pos).collect();
            if points.is_empty() { None } else { Some(points.iter().copied().sum::<Vec3>() / points.len() as f32) }
        }
    }

    fn transform_ring_points(&self, cx: &VCtx, pivot: Vec3, axis: usize) -> Vec<V2> {
        let (u, v) = match axis { 0 => (Vec3::Y, Vec3::Z), 1 => (Vec3::Z, Vec3::X), _ => (Vec3::X, Vec3::Y) };
        // Larger rings are easier to grab, especially on high-DPI displays and touchpads.
        let radius = self.cam.units_per_px(cx.rect.height(), pivot) * 84.0;
        (0..65).map(|i| {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            cx.vp.project(pivot + (u * a.cos() + v * a.sin()) * radius).unwrap_or(V2::new(cx.rect.center().x, cx.rect.center().y))
        }).collect()
    }

    fn transform_gizmo_hit(&self, pos: V2, cx: &VCtx) -> Option<usize> {
        let pivot = self.transform_pivot_world()?;
        let center = cx.vp.project(pivot)?;
        if center.distance(pos) > 154.0 { return None; }
        match self.gizmo_mode {
            GizmoMode::Move | GizmoMode::Scale => {
                // Center handle: free view-plane move, or uniform scale.
                if pos.distance(center) < if self.gizmo_mode == GizmoMode::Scale { 22.0 } else { 18.0 } {
                    return Some(3);
                }
                let world_len = self.cam.units_per_px(cx.rect.height(), pivot) * 108.0;
                for axis in 0..3 {
                    if let Some(end) = cx.vp.project(pivot + unit_axis(axis) * world_len) {
                        // Wide forgiving hit targets: the visible handle is not a pixel-perfect target.
                        let end_radius = if self.gizmo_mode == GizmoMode::Move { 36.0 } else { 38.0 };
                        let shaft_radius = if self.gizmo_mode == GizmoMode::Move { 30.0 } else { 28.0 };
                        if pos.distance(end) < end_radius
                            || (pos.distance(center) > 22.0 && seg_dist(pos, center, end) < shaft_radius)
                        {
                            return Some(axis);
                        }
                    }
                }
            }
            GizmoMode::Rotate => {
                for axis in 0..3 {
                    let pts = self.transform_ring_points(cx, pivot, axis);
                    for pair in pts.windows(2) {
                        if seg_dist(pos, pair[0], pair[1]) < 30.0 { return Some(axis); }
                    }
                }
            }
        }
        None
    }

    fn start_transform_from_gizmo(&mut self, cx: &VCtx, axis: usize, start: V2) {
        let kind = match self.gizmo_mode { GizmoMode::Move => TKind::Grab, GizmoMode::Rotate => TKind::Rotate, GizmoMode::Scale => TKind::Scale };
        self.start_transform(cx, kind, None, true, true);
        if let Modal::Transform(ts) = &mut self.modal {
            // axis 3 is the central uniform-scale handle; None means all axes.
            ts.axis = if axis < 3 { Some(axis) } else { None };
            ts.uniform_scale_drag = self.gizmo_mode == GizmoMode::Scale && axis == 3;
            ts.start = start;
        }
    }

    fn frame(&mut self, selected_only: bool) {
        if selected_only {
            if let Some(index) = self.selected_light { if let Some(light) = self.lights.get(index) { self.cam.frame(light.position, 0.6); return; } }
            if self.camera_selected { self.cam.frame(self.scene_camera.position, 0.8); return; }
        }
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        let mut any = false;
        for (i, o) in self.objs.iter().enumerate() {
            if !o.visible { continue; }
            let m = o.matrix();
            let edit_this = self.mode == Mode::Edit && Some(i) == self.active;
            if selected_only && !edit_this && !o.selected { continue; }
            if selected_only && edit_this {
                for (vi, v) in o.mesh.verts.iter().enumerate() {
                    if o.sel.v.get(vi).copied().unwrap_or(false) {
                        let p = m.transform_point3(*v);
                        lo = lo.min(p); hi = hi.max(p); any = true;
                    }
                }
                continue;
            }
            for v in &o.mesh.verts {
                let p = m.transform_point3(*v);
                lo = lo.min(p); hi = hi.max(p); any = true;
            }
        }
        if !selected_only {
            for light in self.lights.iter().filter(|light| light.visible) {
                let pad = Vec3::splat(0.45);
                lo = lo.min(light.position - pad);
                hi = hi.max(light.position + pad);
                any = true;
            }
            if self.scene_camera.visible {
                let pad = Vec3::splat(0.45);
                lo = lo.min(self.scene_camera.position - pad);
                hi = hi.max(self.scene_camera.position + pad);
                any = true;
            }
        }
        if any {
            self.cam.frame((lo + hi) * 0.5, ((hi - lo).length() * 0.5).max(0.1));
        }
    }

    // ------------------------------------------------------------ transforms
    fn start_transform(&mut self, cx: &VCtx, kind: TKind, custom: Option<Vec3>, push: bool, pop_on_cancel: bool) {
        let scene_target = self.selected_light.is_some() || self.camera_selected;
        let ai = match self.active { Some(i) => i, None if scene_target => 0, None => return };
        let mut ts = TState {
            kind, axis: None, exclude: false, custom, text: String::new(), start: cx.mouse, pivot: Vec3::ZERO,
            orig_obj: Vec::new(), orig_light: None, orig_camera: None, orig_v: Vec::new(), obj: ai, pop_on_cancel,
            uniform_scale_drag: false,
        };
        if scene_target {
            if let Some(index) = self.selected_light {
                if let Some(light) = self.lights.get(index) {
                    ts.orig_light = Some((index, light.position, light.rotation, light.range));
                    ts.pivot = light.position;
                }
            } else if self.camera_selected {
                ts.orig_camera = Some((self.scene_camera.position, self.scene_camera.rotation, self.scene_camera.lens_mm, self.scene_camera.ortho_scale));
                ts.pivot = self.scene_camera.position;
            }
        } else if self.mode == Mode::Object {
            for (i, o) in self.objs.iter().enumerate() {
                if o.selected { ts.orig_obj.push((i, o.pos, o.rot, o.scale)); }
            }
            if ts.orig_obj.is_empty() { return; }
            ts.pivot = ts.orig_obj.iter().map(|x| x.1).sum::<Vec3>() / ts.orig_obj.len() as f32;
        } else {
            let o = &self.objs[ai];
            let m = o.matrix();
            for (i, v) in o.mesh.verts.iter().enumerate() {
                if o.sel.v.get(i).copied().unwrap_or(false) { ts.orig_v.push((i as u32, m.transform_point3(*v))); }
            }
            if ts.orig_v.is_empty() { return; }
            ts.pivot = ts.orig_v.iter().map(|x| x.1).sum::<Vec3>() / ts.orig_v.len() as f32;
        }
        if push { self.push_undo(); }
        self.modal = Modal::Transform(ts);
    }

    fn compute_xf(&self, ts: &TState, cx: &VCtx) -> XfKind {
        let num: Option<f32> = ts.text.parse().ok();
        let axis_dir: Option<Vec3> = ts.axis.map(unit_axis).or(ts.custom);
        let fwd = self.cam.forward();
        let center = cx.vp.min + cx.vp.size * 0.5;
        match ts.kind {
            TKind::Grab => {
                let inv = cx.view.inverse();
                let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
                let s = self.cam.units_per_px(cx.vp.size.y, ts.pivot);
                let d = cx.mouse - ts.start;
                let view_move = right * d.x * s - up * d.y * s;
                let mv = match axis_dir {
                    Some(dir) if !(ts.exclude && ts.axis.is_some()) => {
                        let t = if let Some(n) = num {
                            n
                        } else if let (Some(p0), Some(p1)) = (cx.vp.project(ts.pivot), cx.vp.project(ts.pivot + dir)) {
                            let sv = p1 - p0;
                            let l2 = sv.length_squared();
                            if l2 < 1e-6 { 0.0 } else { d.dot(sv) / l2 }
                        } else { 0.0 };
                        dir * t
                    }
                    Some(dir) => view_move - dir * view_move.dot(dir),
                    None => match num { Some(n) => Vec3::X * n, None => view_move },
                };
                XfKind::Move(mv)
            }
            TKind::Rotate => {
                let ps = cx.vp.project(ts.pivot).unwrap_or(center);
                let (a0, a1) = (ts.start - ps, cx.mouse - ps);
                let axis = ts.axis.map(unit_axis).unwrap_or(fwd);
                let sign = if axis.dot(fwd) > 0.0 { 1.0 } else { -1.0 };
                let ang = match num {
                    Some(n) => n.to_radians(),
                    None => {
                        let d = a1.y.atan2(a1.x) - a0.y.atan2(a0.x);
                        ((d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI) * sign
                    }
                };
                XfKind::Rot(Quat::from_axis_angle(axis, ang))
            }
            TKind::Scale => {
                let ps = cx.vp.project(ts.pivot).unwrap_or(center);
                let d0 = (ts.start - ps).length().max(1.0);
                let f = if ts.uniform_scale_drag {
                    // A central gizmo click starts at the pivot, so use smooth exponential
                    // pointer delta instead of a distance ratio (which would jump on drag start).
                    let vertical_delta = ts.start.y - cx.mouse.y;
                    num.unwrap_or((vertical_delta * 0.01).exp().clamp(0.001, 1000.0))
                } else {
                    num.unwrap_or((cx.mouse - ps).length() / d0)
                };
                XfKind::Scale { f, axis: ts.axis.map(unit_axis), exclude: ts.exclude }
            }
        }
    }

    fn apply_transform(&mut self, ts: &TState, cx: &VCtx) {
        let xf = self.compute_xf(ts, cx);
        if self.mode == Mode::Object {
            for (i, p0, r0, s0) in &ts.orig_obj {
                let o = &mut self.objs[*i];
                match &xf {
                    XfKind::Move(m) => o.pos = *p0 + *m,
                    XfKind::Rot(q) => {
                        o.pos = xf_point(&xf, ts.pivot, *p0);
                        o.rot = (*q * *r0).normalize();
                    }
                    XfKind::Scale { f, axis, exclude } => {
                        o.pos = xf_point(&xf, ts.pivot, *p0);
                        let fv = match axis {
                            None => Vec3::splat(*f),
                            Some(d) => {
                                let mut v = Vec3::ONE;
                                for k in 0..3 {
                                    let w = d[k].abs();
                                    v[k] = if *exclude { 1.0 + (f - 1.0) * (1.0 - w) } else { 1.0 + (f - 1.0) * w };
                                }
                                v
                            }
                        };
                        o.scale = *s0 * fv;
                    }
                }
            }
            if let Some((index, p0, r0, range0)) = ts.orig_light {
                if let Some(light) = self.lights.get_mut(index) {
                    match &xf {
                        XfKind::Move(delta) => light.position = p0 + *delta,
                        XfKind::Rot(rotation) => { light.position = xf_point(&xf, ts.pivot, p0); light.rotation = (*rotation * r0).normalize(); }
                        XfKind::Scale { f, .. } => { light.position = xf_point(&xf, ts.pivot, p0); light.range = (range0 * *f).clamp(0.1, 10000.0); }
                    }
                }
            }
            if let Some((p0, r0, lens0, ortho0)) = ts.orig_camera {
                match &xf {
                    XfKind::Move(delta) => self.scene_camera.position = p0 + *delta,
                    XfKind::Rot(rotation) => { self.scene_camera.position = xf_point(&xf, ts.pivot, p0); self.scene_camera.rotation = (*rotation * r0).normalize(); }
                    XfKind::Scale { f, .. } => {
                        self.scene_camera.ortho_scale = (ortho0 * *f).clamp(0.1, 1000.0);
                        self.scene_camera.lens_mm = (lens0 * *f).clamp(12.0, 200.0);
                    }
                }
            }
        } else {
            let o = &mut self.objs[ts.obj];
            let w2m = o.matrix().inverse();
            for (i, wp) in &ts.orig_v {
                o.mesh.verts[*i as usize] = w2m.transform_point3(xf_point(&xf, ts.pivot, *wp));
            }
            o.rev_geo += 1;
            o.rev_ov += 1;
        }
    }

    fn transform_input(&mut self, keys: &[(Key, Modifiers)], resp: &egui::Response, cx: &VCtx) {
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        let mut ts = match modal { Modal::Transform(t) => t, other => { self.modal = other; return; } };
        let mut confirm = resp.clicked_by(PointerButton::Primary) || resp.drag_stopped();
        let mut cancel = resp.clicked_by(PointerButton::Secondary);
        for (k, m) in keys {
            match k {
                Key::Enter => confirm = true,
                Key::Escape => cancel = true,
                Key::X | Key::Y | Key::Z => {
                    let a = match k { Key::X => 0, Key::Y => 1, _ => 2 };
                    if ts.axis == Some(a) && ts.exclude == m.shift { ts.axis = None; ts.exclude = false; } else { ts.axis = Some(a); ts.exclude = m.shift; }
                }
                Key::Backspace => { ts.text.pop(); }
                Key::Minus => { if ts.text.starts_with('-') { ts.text.remove(0); } else { ts.text.insert(0, '-'); } }
                Key::Period => { if !ts.text.contains('.') { ts.text.push('.'); } }
                Key::Num0 => ts.text.push('0'),
                Key::Num1 => ts.text.push('1'),
                Key::Num2 => ts.text.push('2'),
                Key::Num3 => ts.text.push('3'),
                Key::Num4 => ts.text.push('4'),
                Key::Num5 => ts.text.push('5'),
                Key::Num6 => ts.text.push('6'),
                Key::Num7 => ts.text.push('7'),
                Key::Num8 => ts.text.push('8'),
                Key::Num9 => ts.text.push('9'),
                _ => {}
            }
        }
        if cancel {
            // restore originals
            if self.mode == Mode::Object {
                for (i, p, r, s) in &ts.orig_obj { let o = &mut self.objs[*i]; o.pos = *p; o.rot = *r; o.scale = *s; }
                if let Some((index, p, r, range)) = ts.orig_light { if let Some(light) = self.lights.get_mut(index) { light.position = p; light.rotation = r; light.range = range; } }
                if let Some((p, r, lens, ortho)) = ts.orig_camera {
                    self.scene_camera.position = p;
                    self.scene_camera.rotation = r;
                    self.scene_camera.lens_mm = lens;
                    self.scene_camera.ortho_scale = ortho;
                }
            } else {
                let o = &mut self.objs[ts.obj];
                let w2m = o.matrix().inverse();
                for (i, wp) in &ts.orig_v { o.mesh.verts[*i as usize] = w2m.transform_point3(*wp); }
                o.rev_geo += 1;
                o.rev_ov += 1;
            }
            if ts.pop_on_cancel { self.undo.pop(); }
            return;
        }
        self.apply_transform(&ts, cx);
        if confirm { return; }
        self.modal = Modal::Transform(ts);
    }

    // ------------------------------------------------------------ inset / loopcut / knife / box
    fn inset_input(&mut self, keys: &[(Key, Modifiers)], resp: &egui::Response, cx: &VCtx) {
        let ai = match self.active { Some(i) => i, None => { self.modal = Modal::None; return; } };
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        let (base, base_sel, start, _) = match modal { Modal::Inset { base, base_sel, start, amount } => (base, base_sel, start, amount), other => { self.modal = other; return; } };
        let confirm = resp.clicked_by(PointerButton::Primary) || keys.iter().any(|k| k.0 == Key::Enter);
        let cancel = resp.clicked_by(PointerButton::Secondary) || keys.iter().any(|k| k.0 == Key::Escape);
        let amount = ((cx.mouse.x - start.x) / 250.0).clamp(0.0, 0.95);
        let o = &mut self.objs[ai];
        if cancel {
            o.mesh = base;
            o.sel = base_sel;
            o.touch();
            self.undo.pop();
            return;
        }
        o.mesh = base.clone();
        o.sel = base_sel.clone();
        ops::inset(&mut o.mesh, &mut o.sel, amount);
        o.touch();
        self.status = format!("Inset {:.0}%", amount * 100.0);
        if confirm { return; }
        self.modal = Modal::Inset { base, base_sel, start, amount };
    }

    pub fn pick_edge(&self, cx: &VCtx, max_px: f32, only_quads: bool) -> Option<Edge> {
        let ai = self.active?;
        let o = &self.objs[ai];
        let m = o.matrix();
        let front = self.front_flags(o, cx);
        let ef = o.mesh.edge_faces();
        let mut best: Option<(f32, Edge)> = None;
        for (e, fs) in &ef {
            if !self.view.xray && !fs.iter().any(|&f| front[f]) { continue; }
            if only_quads && !fs.iter().all(|&f| o.mesh.faces[f].len() == 4) { continue; }
            let (a, b) = (cx.vp.project(m.transform_point3(o.mesh.verts[e.0 as usize])), cx.vp.project(m.transform_point3(o.mesh.verts[e.1 as usize])));
            if let (Some(a), Some(b)) = (a, b) {
                let d = seg_dist(cx.mouse, a, b);
                if d < max_px && best.map_or(true, |x| d < x.0) { best = Some((d, *e)); }
            }
        }
        best.map(|x| x.1)
    }

    fn loopcut_input(&mut self, ui: &egui::Ui, keys: &[(Key, Modifiers)], resp: &egui::Response, cx: &VCtx) {
        let ai = match self.active { Some(i) => i, None => { self.modal = Modal::None; return; } };
        let hover = self.pick_edge(cx, 40.0, true);
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        let mut cuts = match modal { Modal::LoopCut { cuts, .. } => cuts, other => { self.modal = other; return; } };
        for (k, _) in keys {
            match k {
                Key::ArrowUp | Key::PageUp | Key::Plus | Key::Equals => cuts = (cuts + 1).min(32),
                Key::ArrowDown | Key::PageDown | Key::Minus => cuts = cuts.saturating_sub(1).max(1),
                _ => {}
            }
        }
        if self.settings.input == InputMode::Mouse {
            let dy = ui.input(|i| i.raw_scroll_delta.y);
            if dy > 0.0 { cuts = (cuts + 1).min(32); } else if dy < 0.0 { cuts = cuts.saturating_sub(1).max(1); }
        }
        if keys.iter().any(|k| k.0 == Key::Escape) || resp.clicked_by(PointerButton::Secondary) { return; }
        if resp.clicked_by(PointerButton::Primary) || keys.iter().any(|k| k.0 == Key::Enter) {
            if let Some(e) = hover {
                self.push_undo();
                let o = &mut self.objs[ai];
                if ops::loop_cut(&mut o.mesh, &mut o.sel, e, cuts) {
                    o.touch();
                    self.sel_mode = SelMode::Edge;
                } else {
                    self.undo.pop();
                }
            }
            return;
        }
        let preview = match hover {
            Some(e) => { let o = &self.objs[ai]; let ef = o.mesh.edge_faces(); ops::ring_preview(&o.mesh, &ef, e) }
            None => Vec::new(),
        };
        self.modal = Modal::LoopCut { cuts, hover, preview };
    }

    fn knife_input(&mut self, keys: &[(Key, Modifiers)], resp: &egui::Response, cx: &VCtx) {
        let ai = match self.active { Some(i) => i, None => { self.modal = Modal::None; return; } };
        if keys.iter().any(|k| k.0 == Key::Escape) || resp.clicked_by(PointerButton::Secondary) { self.modal = Modal::None; return; }
        let mut start = match &self.modal { Modal::Knife { start } => *start, _ => None };
        if resp.drag_started_by(PointerButton::Primary) { start = Some(cx.mouse); }
        if resp.drag_stopped() {
            if let Some(p0) = start {
                self.push_undo();
                let o = &mut self.objs[ai];
                let m = o.matrix();
                let proj = |p: Vec3| cx.vp.project(m.transform_point3(p));
                let n = ops::knife(&mut o.mesh, &mut o.sel, p0, cx.mouse, &proj);
                if n == 0 { self.undo.pop(); } else { o.touch(); self.sel_mode = SelMode::Vert; self.status = format!("Knife: {} cuts", n); }
            }
            self.modal = Modal::None;
            return;
        }
        self.modal = Modal::Knife { start };
    }

    fn boxselect_input(&mut self, keys: &[(Key, Modifiers)], resp: &egui::Response, cx: &VCtx, shift: bool, ctrl: bool) {
        let start = match &self.modal { Modal::BoxSelect { start } => *start, _ => return };
        if keys.iter().any(|k| k.0 == Key::Escape) { self.modal = Modal::None; return; }
        if resp.drag_stopped() || !resp.dragged() {
            self.modal = Modal::None;
            let (lo, hi) = (start.min(cx.mouse), start.max(cx.mouse));
            if (hi - lo).length() > 3.0 { self.box_select(cx, lo, hi, shift, ctrl); }
        }
    }

    // ------------------------------------------------------------ selection
    fn front_flags(&self, o: &Object, cx: &VCtx) -> Vec<bool> {
        if self.view.xray { return vec![true; o.mesh.faces.len()]; }
        let m = o.matrix();
        let eye = self.cam.eye();
        let fwd = self.cam.forward();
        o.mesh.faces.iter().map(|f| {
            let n = m.transform_vector3(o.mesh.face_normal(f));
            let to_eye = if self.cam.ortho { -fwd } else { eye - m.transform_point3(o.mesh.face_center(f)) };
            let _ = cx;
            n.dot(to_eye) > 0.0
        }).collect()
    }

    fn pick_elem(&self, cx: &VCtx) -> Pick {
        let ai = match self.active { Some(i) => i, None => return Pick::None };
        let o = &self.objs[ai];
        let m = o.matrix();
        let front = self.front_flags(o, cx);
        match self.sel_mode {
            SelMode::Vert => {
                let vf = o.mesh.vert_faces();
                let mut best: Option<(f32, u32)> = None;
                for (i, v) in o.mesh.verts.iter().enumerate() {
                    if !vf[i].iter().any(|&f| front[f]) { continue; }
                    if let Some(s) = cx.vp.project(m.transform_point3(*v)) {
                        let d = s.distance(cx.mouse);
                        if d < 14.0 && best.map_or(true, |b| d < b.0) { best = Some((d, i as u32)); }
                    }
                }
                best.map_or(Pick::None, |b| Pick::Vert(b.1))
            }
            SelMode::Edge => self.pick_edge(cx, 12.0, false).map_or(Pick::None, Pick::Edge),
            SelMode::Face => {
                let (ro, rd) = cx.vp.ray(cx.mouse);
                let inv = m.inverse();
                let (lo, ld) = (inv.transform_point3(ro), inv.transform_vector3(rd));
                let mut best: Option<(f32, usize)> = None;
                for (fi, f) in o.mesh.faces.iter().enumerate() {
                    for j in 1..f.len().saturating_sub(1) {
                        let (a, b, c) = (o.mesh.verts[f[0] as usize], o.mesh.verts[f[j] as usize], o.mesh.verts[f[j + 1] as usize]);
                        if let Some(t) = ray_tri(lo, ld, a, b, c) {
                            if best.map_or(true, |x| t < x.0) { best = Some((t, fi)); }
                        }
                    }
                }
                if self.view.xray || best.is_none() {
                    // fall back to nearest face dot
                    let mut nb: Option<(f32, usize)> = None;
                    for (fi, f) in o.mesh.faces.iter().enumerate() {
                        if let Some(s) = cx.vp.project(m.transform_point3(o.mesh.face_center(f))) {
                            let d = s.distance(cx.mouse);
                            if d < 20.0 && nb.map_or(true, |b| d < b.0) { nb = Some((d, fi)); }
                        }
                    }
                    if best.is_none() || self.view.xray { if let Some(n) = nb { return Pick::Face(n.1); } }
                }
                best.map_or(Pick::None, |b| Pick::Face(b.1))
            }
        }
    }

    fn click_select(&mut self, cx: &VCtx, shift: bool, alt: bool) {
        if self.mode == Mode::Object {
            let (ro, rd) = cx.vp.ray(cx.mouse);
            let mut best: Option<(f32, usize)> = None;
            for (i, o) in self.objs.iter().enumerate() {
                if !o.visible { continue; }
                let inv = o.matrix().inverse();
                let (lo, ld) = (inv.transform_point3(ro), inv.transform_vector3(rd));
                for f in &o.mesh.faces {
                    for j in 1..f.len().saturating_sub(1) {
                        if let Some(t) = ray_tri(lo, ld, o.mesh.verts[f[0] as usize], o.mesh.verts[f[j] as usize], o.mesh.verts[f[j + 1] as usize]) {
                            if best.map_or(true, |b| t < b.0) { best = Some((t, i)); }
                        }
                    }
                }
            }
            match best {
                Some((_, i)) => {
                    if !shift { for o in &mut self.objs { o.selected = false; } }
                    self.objs[i].selected = if shift { !self.objs[i].selected } else { true };
                    self.active = Some(i);
                    self.selected_light = None;
                    self.camera_selected = false;
                }
                None => if !shift { for o in &mut self.objs { o.selected = false; } self.active = None; self.selected_light = None; self.camera_selected = false; },
            }
            return;
        }
        let ai = match self.active { Some(i) => i, None => return };
        let sm = self.sel_mode;
        if alt {
            if let Some(e) = self.pick_edge(cx, 14.0, false) {
                let o = &mut self.objs[ai];
                let lp = ops::edge_loop(&o.mesh, e);
                if !shift { o.sel.clear(); }
                o.sel.e.extend(lp);
                self.sel_mode = SelMode::Edge;
                o.sel.flush(&o.mesh, SelMode::Edge);
                o.rev_ov += 1;
            }
            return;
        }
        let pick = self.pick_elem(cx);
        let o = &mut self.objs[ai];
        o.sel.resize_to(&o.mesh);
        let was = match &pick {
            Pick::Vert(v) => o.sel.v[*v as usize],
            Pick::Edge(e) => o.sel.e.contains(e),
            Pick::Face(f) => o.sel.f[*f],
            Pick::None => false,
        };
        if !shift { o.sel.clear(); }
        match pick {
            Pick::Vert(v) => o.sel.v[v as usize] = !(shift && was),
            Pick::Edge(e) => { if shift && was { o.sel.e.remove(&e); } else { o.sel.e.insert(e); } }
            Pick::Face(f) => o.sel.f[f] = !(shift && was),
            Pick::None => {}
        }
        o.sel.flush(&o.mesh, sm);
        o.rev_ov += 1;
    }

    fn box_select(&mut self, cx: &VCtx, lo: V2, hi: V2, shift: bool, ctrl: bool) {
        let inside = |p: V2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        if self.mode == Mode::Object {
            if !shift && !ctrl {
                for o in &mut self.objs { o.selected = false; }
                self.selected_light = None;
                self.camera_selected = false;
            }
            let mut last = None;
            for (i, o) in self.objs.iter_mut().enumerate() {
                if let Some(s) = cx.vp.project(o.pos) {
                    if inside(s) { o.selected = !ctrl; last = Some(i); }
                }
            }
            if let Some(i) = last { if !ctrl { self.active = Some(i); } }
            return;
        }
        let ai = match self.active { Some(i) => i, None => return };
        let sm = self.sel_mode;
        let front = self.front_flags(&self.objs[ai], cx);
        let o = &mut self.objs[ai];
        let m = o.matrix();
        o.sel.resize_to(&o.mesh);
        if !shift && !ctrl { o.sel.clear(); }
        let val = !ctrl;
        let scr: Vec<Option<V2>> = o.mesh.verts.iter().map(|v| cx.vp.project(m.transform_point3(*v))).collect();
        match sm {
            SelMode::Vert => {
                let vf = o.mesh.vert_faces();
                for i in 0..o.mesh.verts.len() {
                    if let Some(s) = scr[i] {
                        if inside(s) && vf[i].iter().any(|&f| front[f]) { o.sel.v[i] = val; }
                    }
                }
            }
            SelMode::Edge => {
                let ef = o.mesh.edge_faces();
                for (e, fs) in ef {
                    if !fs.iter().any(|&f| front[f]) { continue; }
                    if let (Some(a), Some(b)) = (scr[e.0 as usize], scr[e.1 as usize]) {
                        if inside(a) && inside(b) { if val { o.sel.e.insert(e); } else { o.sel.e.remove(&e); } }
                    }
                }
            }
            SelMode::Face => {
                for (fi, f) in o.mesh.faces.iter().enumerate() {
                    if !front[fi] { continue; }
                    if let Some(s) = cx.vp.project(m.transform_point3(o.mesh.face_center(f))) {
                        if inside(s) { o.sel.f[fi] = val; }
                    }
                }
            }
        }
        o.sel.flush(&o.mesh, sm);
        o.rev_ov += 1;
    }

    // ------------------------------------------------------------ gizmo + overlays
    fn gizmo_items(&self, cx: &VCtx) -> Vec<(f32, V2, Color32, &'static str, bool, Vec3)> {
        let c = gizmo_center(cx.rect);
        let r = 36.0;
        let mut items = Vec::new();
        let cols = [Color32::from_rgb(220, 70, 80), Color32::from_rgb(130, 200, 60), Color32::from_rgb(70, 130, 230)];
        let names = ["X", "Y", "Z"];
        for a in 0..3 {
            for sign in [1.0f32, -1.0] {
                let d = unit_axis(a) * sign;
                let v = cx.view.transform_vector3(d);
                items.push((v.z, c + V2::new(v.x, -v.y) * r, cols[a], names[a], sign > 0.0, d));
            }
        }
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        items
    }

    fn gizmo_click(&mut self, pos: V2, rect: egui::Rect) -> bool {
        let cx = self.make_cx(rect, pos);
        let items = self.gizmo_items(&cx);
        for it in items.iter().rev() {
            if it.1.distance(pos) < 14.0 {
                if it.5.z.abs() > 0.5 { self.cam.yaw = -std::f32::consts::FRAC_PI_2; }
                self.cam.look_along(it.5);
                self.cam.ortho = true;
                return true;
            }
        }
        false
    }

    fn paint_overlays(&self, painter: &egui::Painter, cx: &VCtx) {
        let font = egui::FontId::proportional(13.0);
        // gizmo
        let c = gizmo_center(cx.rect);
        painter.circle_filled(p2(c), 46.0, Color32::from_white_alpha(115));
        painter.circle_stroke(p2(c), 46.0, Stroke::new(1.0_f32, Color32::from_black_alpha(28)));
        for (_, p, col, name, pos, _) in self.gizmo_items(cx) {
            if pos { painter.line_segment([p2(c), p2(p)], Stroke::new(2.0_f32, col)); }
            if pos {
                painter.circle_filled(p2(p), 9.0, col);
                painter.text(p2(p), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.0), Color32::BLACK);
            } else {
                painter.circle_filled(p2(p), 6.5, col.gamma_multiply(0.45));
            }
        }
        // Blender-like transform manipulator at the current selection median.
        if matches!(self.modal, Modal::None) {
            if let Some(pivot) = self.transform_pivot_world() {
              if let Some(center) = cx.vp.project(pivot) {
                painter.circle_filled(p2(center), 4.0, Color32::from_gray(235));
                let cols = [Color32::from_rgb(220, 91, 111), Color32::from_rgb(91, 166, 125), Color32::from_rgb(91, 139, 210)];
                let hovered_axis = self.transform_gizmo_hit(cx.mouse, cx);
                match self.gizmo_mode {
                    GizmoMode::Move | GizmoMode::Scale => {
                        let world_len = self.cam.units_per_px(cx.rect.height(), pivot) * 108.0;
                        for axis in 0..3 {
                            if let Some(end) = cx.vp.project(pivot + unit_axis(axis) * world_len) {
                                let hot = hovered_axis == Some(axis);
                                let width = if hot { 6.5_f32 } else { 4.5_f32 };
                                painter.line_segment([p2(center), p2(end)], Stroke::new(width, cols[axis]));
                                if self.gizmo_mode == GizmoMode::Move {
                                    let radius = if hot { 10.5 } else { 8.5 };
                                    painter.circle_filled(p2(end), radius, cols[axis]);
                                    painter.circle_stroke(p2(end), radius, Stroke::new(1.0_f32, Color32::from_gray(54)));
                                } else {
                                    // Scale retains the flat rounded-square handles, without glossy highlights.
                                    let cap = if hot { 19.0 } else { 16.0 };
                                    let cap_rect = egui::Rect::from_center_size(p2(end), egui::vec2(cap, cap));
                                    painter.rect_filled(cap_rect, 4.0, cols[axis]);
                                    painter.rect_stroke(cap_rect, 4.0, Stroke::new(1.2_f32, Color32::from_gray(54)));
                                }
                            }
                        }
                        let center_hot = hovered_axis == Some(3);
                        if self.gizmo_mode == GizmoMode::Move {
                            let radius = if center_hot { 11.0 } else { 9.0 };
                            painter.circle_filled(p2(center), radius, Color32::from_gray(242));
                            painter.circle_stroke(p2(center), radius, Stroke::new(if center_hot { 2.0_f32 } else { 1.1_f32 }, Color32::from_gray(65)));
                        } else {
                            let center_size = if center_hot { 20.0 } else { 17.0 };
                            let center_rect = egui::Rect::from_center_size(p2(center), egui::vec2(center_size, center_size));
                            painter.rect_filled(center_rect, 4.0, Color32::from_rgb(232, 235, 238));
                            painter.rect_stroke(center_rect, 4.0, Stroke::new(if center_hot { 2.0_f32 } else { 1.1_f32 }, Color32::from_gray(65)));
                        }
                    }
                    GizmoMode::Rotate => {
                        for axis in 0..3 {
                            let hot = hovered_axis == Some(axis);
                            let pts = self.transform_ring_points(cx, pivot, axis);
                            if hot {
                                for pair in pts.windows(2) { painter.line_segment([p2(pair[0]), p2(pair[1])], Stroke::new(13.0_f32, cols[axis].gamma_multiply(0.16))); }
                            }
                            for pair in pts.windows(2) { painter.line_segment([p2(pair[0]), p2(pair[1])], Stroke::new(if hot { 6.0_f32 } else { 4.0_f32 }, cols[axis])); }
                        }
                    }
                }
              }
            }
        }

        // viewport label
        let ai = self.active.filter(|&i| i < self.objs.len());
        let active_label = if let Some(index) = self.selected_light { self.lights.get(index).map(|l| format!("(Light) {}", l.name)).unwrap_or_default() } else if self.camera_selected { format!("(Camera) {}", self.scene_camera.name) } else { ai.map_or(String::new(), |i| format!("({}) {}", if self.mode == Mode::Edit { "Edit" } else { "Obj" }, self.objs[i].name)) };
        let label = format!("{}\n{}", if self.cam.ortho { "Orthographic" } else { "Perspective" }, active_label);
        let label_col = if self.settings.ui_mode == UiMode::Dark { Color32::from_rgb(220,228,232) } else { Color32::from_rgb(47,65,58) };
        painter.text(egui::pos2(cx.rect.left() + 12.0, cx.rect.top() + 10.0), egui::Align2::LEFT_TOP, label, font.clone(), label_col);

        // modal HUD
        let mut hud = String::new();
        match &self.modal {
            Modal::Transform(ts) => {
                let k = match ts.kind { TKind::Grab => "Grab", TKind::Rotate => "Rotate", TKind::Scale => "Scale" };
                let ax = ts.axis.map(|a| format!(" {}{}", if ts.exclude { "-" } else { "" }, ["X", "Y", "Z"][a])).unwrap_or_default();
                hud = format!("{}{}   {}   [LMB/Enter confirm, Esc/RMB cancel, X/Y/Z axis, type a number]", k, ax, ts.text);
            }
            Modal::Inset { amount, .. } => hud = format!("Inset {:.0}%  [move mouse right, click to confirm]", amount * 100.0),
            Modal::LoopCut { cuts, preview, .. } => {
                hud = format!("Loop Cut: {} cut(s)  [click to cut, wheel / Up / Down = count, Esc cancel]", cuts);
                if let Some(ai) = ai {
                    let m = self.objs[ai].matrix();
                    for (a, b) in preview {
                        if let (Some(a), Some(b)) = (cx.vp.project(m.transform_point3(*a)), cx.vp.project(m.transform_point3(*b))) {
                            painter.line_segment([p2(a), p2(b)], Stroke::new(2.5_f32, Color32::from_rgb(180, 129, 52)));
                        }
                    }
                }
            }
            Modal::Knife { start } => {
                hud = "Knife: drag a line across the mesh  [Esc cancel]".into();
                if let Some(s) = start { painter.line_segment([p2(*s), p2(cx.mouse)], Stroke::new(2.0_f32, Color32::from_rgb(183, 128, 82))); }
            }
            Modal::BoxSelect { start } => {
                let r = egui::Rect::from_two_pos(p2(*start), p2(cx.mouse));
                painter.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 72));
                painter.rect_stroke(r, 5.0, Stroke::new(1.2_f32, Color32::from_rgb(102, 163, 144)));
            }
            Modal::None => {}
        }
        if !hud.is_empty() {
            painter.text(egui::pos2(cx.rect.center().x, cx.rect.bottom() - 14.0), egui::Align2::CENTER_BOTTOM, hud, font, if self.settings.ui_mode == UiMode::Dark { Color32::from_rgb(224,232,236) } else { Color32::from_rgb(68,91,81) });
        }
    }
}
