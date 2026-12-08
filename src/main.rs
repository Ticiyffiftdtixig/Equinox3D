#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod formats;
mod mesh;
mod modifiers;
mod ops;
mod panels;
mod render;
mod viewport;

use camera::Camera;
use eframe::egui;
use glam::{Mat4, Quat, Vec2, Vec3};
use mesh::*;
use modifiers::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

pub type V2 = glam::Vec2;

// ---------------------------------------------------------------- settings
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Mouse,
    Touchpad,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum UiMode { Light, Dark }
impl Default for UiMode { fn default() -> Self { Self::Light } }
impl UiMode { pub fn name(self) -> &'static str { match self { Self::Light => "Light", Self::Dark => "Dark" } } }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Workspace { Viewport, Shading, Texture, Rendering, Baking, Scripting }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GizmoMode { Move, Rotate, Scale }

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub input: InputMode,
    pub first_run: bool,
    pub low_end: bool,
    pub undo_steps: usize,
    pub orbit_sens: f32,
    pub pan_sens: f32,
    pub zoom_sens: f32,
    pub invert_zoom: bool,
    pub max_view_subsurf: u8,
    pub overlay_verts: bool,
    pub wire_on_solid: bool,
    pub max_overlay_verts: usize,
    pub ui_scale: f32,
    pub tool_shelf_width: f32,
    pub properties_width: f32,
    /// Incremented to discard egui persisted panel geometry and restore default sizes.
    pub panel_layout_generation: u32,
    pub ui_mode: UiMode,
    pub classic_ui: bool,
    pub autosave_enabled: bool,
    pub autosave_interval_secs: u32,
    pub show_tool_shelf: bool,
    pub show_properties: bool,
    pub language: usize,
    pub custom_accent: [u8; 3],
    pub classic_brightness: f32,
    pub classic_warmth: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            input: InputMode::Mouse,
            first_run: true,
            low_end: false,
            undo_steps: 40,
            orbit_sens: 1.0,
            pan_sens: 1.0,
            zoom_sens: 1.0,
            invert_zoom: false,
            max_view_subsurf: 3,
            overlay_verts: true,
            wire_on_solid: false,
            max_overlay_verts: 40_000,
            ui_scale: 1.0,
            tool_shelf_width: 124.0,
            properties_width: 310.0,
            panel_layout_generation: 0,
            ui_mode: UiMode::Light,
            classic_ui: false,
            autosave_enabled: true,
            autosave_interval_secs: 120,
            show_tool_shelf: true,
            show_properties: true,
            language: 0,
            custom_accent: [102, 163, 144],
            classic_brightness: 0.0,
            classic_warmth: 0.0,
        }
    }
}

impl Settings {
    pub fn set_low_end(&mut self, on: bool) {
        self.low_end = on;
        if on {
            self.undo_steps = 12;
            self.max_view_subsurf = 1;
            self.max_overlay_verts = 8_000;
            self.wire_on_solid = false;
        } else {
            self.undo_steps = 40;
            self.max_view_subsurf = 3;
            self.max_overlay_verts = 40_000;
        }
    }
}

// ---------------------------------------------------------------- scene
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Object,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    Wire,
    Solid,
    Textured,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShaderKind {
    Studio = 0,
    Matcap = 1,
    Toon = 2,
    Normals = 3,
    Unlit = 4,
    Cinematic = 5,
}

impl ShaderKind {
    pub const ALL: [ShaderKind; 6] = [ShaderKind::Studio, ShaderKind::Matcap, ShaderKind::Toon, ShaderKind::Normals, ShaderKind::Unlit, ShaderKind::Cinematic];
    pub fn name(&self) -> &'static str {
        match self {
            ShaderKind::Studio => "Studio",
            ShaderKind::Matcap => "Matcap",
            ShaderKind::Toon => "Toon",
            ShaderKind::Normals => "Normals",
            ShaderKind::Unlit => "Unlit",
            ShaderKind::Cinematic => "Cinematic",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LightKind { Point, Sun, Spot, Area }

impl LightKind {
    pub fn name(self) -> &'static str { match self { Self::Point => "Point", Self::Sun => "Sun", Self::Spot => "Spot", Self::Area => "Area" } }
}

/// A light is a first-class scene item with its own transform and inspector settings.
#[derive(Clone)]
pub struct SceneLight {
    pub name: String,
    pub kind: LightKind,
    pub position: Vec3,
    pub rotation: Quat,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub size: f32,
    pub spot_angle: f32,
    pub cast_shadows: bool,
    pub visible: bool,
}

impl Default for SceneLight {
    fn default() -> Self {
        Self { name: "Point Light".into(), kind: LightKind::Point, position: Vec3::new(2.0, 2.0, 3.0), rotation: Quat::IDENTITY, color: [1.0, 0.86, 0.68], intensity: 3.0, range: 8.0, size: 0.25, spot_angle: 0.785, cast_shadows: true, visible: true }
    }
}

#[derive(Clone)]
pub struct SceneCamera {
    pub name: String,
    pub position: Vec3,
    pub rotation: Quat,
    pub lens_mm: f32,
    pub orthographic: bool,
    pub ortho_scale: f32,
    pub clip_start: f32,
    pub clip_end: f32,
    pub active: bool,
    pub visible: bool,
}

impl Default for SceneCamera {
    fn default() -> Self {
        let position = Vec3::new(7.0, -9.0, 6.0);
        let rotation = Quat::from_rotation_arc(-Vec3::Z, (-position).normalize_or_zero());
        Self { name: "Camera".into(), position, rotation, lens_mm: 50.0, orthographic: false, ortho_scale: 10.0, clip_start: 0.05, clip_end: 1000.0, active: true, visible: true }
    }
}

pub struct ViewSettings {
    pub shading: Shading,
    pub shader: ShaderKind,
    pub xray: bool,
    pub overlays: bool,
    pub backcull: bool,
    pub grid: bool,
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
    pub ambient_strength: f32,
    /// Fast ground-plane shadow preview; not a full shadow-map renderer.
    pub ground_shadows: bool,
    pub shadow_strength: f32,
}

#[derive(Clone)]
pub struct Object {
    pub id: u64,
    pub name: String,
    pub mesh: Mesh,
    pub sel: Selection,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub mods: Vec<Modifier>,
    pub smooth: bool,
    pub color: [f32; 3],
    /// Per-face-corner UV offsets layered on top of the current automatic projection.
    pub uv_offsets: Vec<Vec<Vec2>> ,
    pub visible: bool,
    pub selected: bool,
    pub rev_geo: u64,
    pub rev_ov: u64,
}

impl Object {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rot, self.pos)
    }
    pub fn touch(&mut self) {
        self.rev_geo += 1;
        self.rev_ov += 1;
    }
}

#[derive(Clone)]
pub struct Snapshot {
    pub objs: Vec<Object>,
    pub active: Option<usize>,
    pub lights: Vec<SceneLight>,
    pub selected_light: Option<usize>,
    pub scene_camera: SceneCamera,
    pub camera_selected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TKind {
    Grab,
    Rotate,
    Scale,
}

pub struct TState {
    pub kind: TKind,
    pub axis: Option<usize>,
    pub exclude: bool,
    pub custom: Option<Vec3>,
    pub text: String,
    pub start: V2,
    pub pivot: Vec3,
    pub orig_obj: Vec<(usize, Vec3, Quat, Vec3)>,
    pub orig_light: Option<(usize, Vec3, Quat, f32)>,
    pub orig_camera: Option<(Vec3, Quat, f32, f32)>,
    pub orig_v: Vec<(u32, Vec3)>,
    pub obj: usize,
    pub pop_on_cancel: bool,
    pub uniform_scale_drag: bool,
}

pub enum Modal {
    None,
    Transform(TState),
    Inset { base: Mesh, base_sel: Selection, start: V2, amount: f32 },
    LoopCut { cuts: usize, hover: Option<Edge>, preview: Vec<(Vec3, Vec3)> },
    Knife { start: Option<V2> },
    BoxSelect { start: V2 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PropTab {
    Object,
    Modifiers,
    View,
}

pub struct App {
    pub objs: Vec<Object>,
    pub active: Option<usize>,
    pub next_id: u64,
    pub mode: Mode,
    pub sel_mode: SelMode,
    pub gizmo_mode: GizmoMode,
    pub cam: Camera,
    pub view: ViewSettings,
    pub settings: Settings,
    pub modal: Modal,
    pub undo: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
    pub gpu: Arc<Mutex<render::GpuShared>>,
    pub uploaded: HashMap<u64, (u64, u64)>,
    pub show_prefs: bool,
    pub pending_preferences_open: bool,
    pub pending_documentation_open: bool,
    pub show_file: bool,
    pub file_path: String,
    pub file_msg: String,
    pub add_menu: Option<egui::Pos2>,
    pub tab: PropTab,
    pub status: String,
    pub vp_size: egui::Vec2,
    pub pending: Vec<viewport::Action>,
    pub workspace: Workspace,
    pub texture_mapping: mesh::TextureMapping,
    pub texture_path: String,
    pub texture_status: String,
    pub last_autosave: std::time::Instant,
    pub autosave_path: std::path::PathBuf,
    pub show_rename: bool,
    pub rename_buffer: String,
    pub show_docs: bool,
    pub docs_language: usize,
    pub docs_tab: usize,
    pub show_uv_menu: bool,
    pub texture_preview: Option<egui::TextureHandle>,
    pub uv_drag: Option<(Vec2, Vec<(usize, usize, Vec2)>)>,
    pub show_context_menu: bool,
    pub context_menu_pos: Option<egui::Pos2>,
    pub lights: Vec<SceneLight>,
    pub selected_light: Option<usize>,
    pub scene_camera: SceneCamera,
    pub camera_selected: bool,
    pub bake_resolution: u32,
    pub bake_with_lighting: bool,
    pub bake_status: String,
    pub script_text: String,
    pub script_output: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = cc
            .storage
            .and_then(|s| s.get_string("settings"))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut visuals = egui::Visuals::light();
        visuals.window_rounding = 9.0.into();
        cc.egui_ctx.set_visuals(visuals);
        let autosave_path = Self::default_autosave_path();
        let docs_language = settings.language.min(3);
        let mut app = App {
            objs: Vec::new(),
            active: None,
            next_id: 1,
            mode: Mode::Object,
            sel_mode: SelMode::Vert,
            gizmo_mode: GizmoMode::Move,
            cam: Camera::default(),
            view: ViewSettings { shading: Shading::Solid, shader: ShaderKind::Studio, xray: false, overlays: true, backcull: false, grid: true, sun_direction: Vec3::new(0.35, 0.55, 0.75).normalize(), sun_intensity: 1.0, ambient_strength: 0.35, ground_shadows: true, shadow_strength: 0.38 },
            settings,
            modal: Modal::None,
            undo: Vec::new(),
            redo: Vec::new(),
            gpu: Arc::new(Mutex::new(render::GpuShared::default())),
            uploaded: HashMap::new(),
            show_prefs: false,
            pending_preferences_open: false,
            pending_documentation_open: false,
            show_file: false,
            file_path: "model.obj".into(),
            file_msg: String::new(),
            add_menu: None,
            tab: PropTab::Object,
            status: String::new(),
            vp_size: egui::vec2(800.0, 600.0),
            pending: Vec::new(),
            workspace: Workspace::Viewport,
            texture_mapping: mesh::TextureMapping::Box,
            texture_path: String::new(),
            texture_status: String::new(),
            last_autosave: std::time::Instant::now(),
            autosave_path,
            show_rename: false,
            rename_buffer: String::new(),
            show_docs: false,
            docs_language,
            docs_tab: 0,
            show_uv_menu: false,
            texture_preview: None,
            uv_drag: None,
            show_context_menu: false,
            context_menu_pos: None,
            lights: Vec::new(),
            selected_light: None,
            scene_camera: SceneCamera::default(),
            camera_selected: false,
            bake_resolution: 1024,
            bake_with_lighting: true,
            bake_status: String::new(),
            script_text: String::from("# Equinox Script — safe scene commands\ncube Starter\nmove 0 0 1\n"),
            script_output: String::new(),
        };
        if !app.load_autosave() {
            app.add_object("Cube", Mesh::cube());
            app.add_default_scene_sun();
            // Treat the starter scene as the initial document state, not as an undoable edit.
            app.undo.clear();
            app.redo.clear();
        }
        app
    }


    pub fn tr(&self, en: &'static str, ru: &'static str, es: &'static str, de: &'static str) -> &'static str {
        match self.settings.language { 1 => ru, 2 => es, 3 => de, _ => en }
    }

    fn add_default_scene_sun(&mut self) {
        let mut sun = SceneLight::default();
        sun.name = "Sun".into();
        sun.kind = LightKind::Sun;
        sun.position = Vec3::new(0.0, 0.0, 4.0);
        sun.rotation = Quat::from_rotation_arc(Vec3::Z, self.view.sun_direction.normalize_or_zero());
        sun.color = [1.0, 1.0, 0.92];
        sun.intensity = self.view.sun_intensity;
        sun.range = 0.0;
        self.lights.push(sun);
    }

    pub fn add_light(&mut self, name: &str, position: Vec3, color: [f32; 3], intensity: f32, range: f32) {
        self.add_light_kind(LightKind::Point, name, position, color, intensity, range);
    }

    pub fn add_light_kind(&mut self, kind: LightKind, name: &str, position: Vec3, color: [f32; 3], intensity: f32, range: f32) {
        self.push_undo();
        let mut light = SceneLight::default();
        light.name = name.to_string();
        light.kind = kind;
        light.position = position;
        light.color = color;
        light.intensity = intensity;
        light.range = range.max(0.1);
        if kind == LightKind::Sun { light.range = 0.0; }
        self.lights.push(light);
        self.selected_light = Some(self.lights.len() - 1);
        self.camera_selected = false;
        self.active = None;
        for object in &mut self.objs { object.selected = false; }
        self.mode = Mode::Object;
        self.tab = PropTab::Object;
        self.status = format!("Added {} light: {name}", kind.name());
    }

    pub fn add_scene_camera(&mut self) {
        self.push_undo();
        self.scene_camera = SceneCamera::default();
        self.camera_selected = true;
        self.selected_light = None;
        self.active = None;
        for object in &mut self.objs { object.selected = false; }
        self.mode = Mode::Object;
        self.tab = PropTab::Object;
        self.status = "Added scene camera".into();
    }

    pub fn select_light(&mut self, index: usize) {
        if index >= self.lights.len() { return; }
        self.selected_light = Some(index);
        self.camera_selected = false;
        self.active = None;
        for object in &mut self.objs { object.selected = false; }
        self.mode = Mode::Object;
        self.tab = PropTab::Object;
    }

    pub fn select_scene_camera(&mut self) {
        self.selected_light = None;
        self.camera_selected = true;
        self.active = None;
        for object in &mut self.objs { object.selected = false; }
        self.mode = Mode::Object;
        self.tab = PropTab::Object;
    }

    /// Bake the active object's base color and optional simple diffuse lighting into a PNG.
    /// This pass does not calculate cast shadows, indirect bounce light or ambient occlusion.
    pub fn bake_active_texture(&self, path: &str, resolution: u32, with_lighting: bool) -> Result<(), String> {
        use image::{Rgba, RgbaImage};
        let index = self.active.filter(|&i| i < self.objs.len()).ok_or("Select an object to bake")?;
        let object = &self.objs[index];
        let mesh = &object.mesh;
        if mesh.faces.is_empty() { return Err("The active object has no faces".into()); }
        let size = resolution.clamp(64, 4096);
        let mut image = RgbaImage::new(size, size);
        let matrix = object.matrix();
        let normal_matrix = glam::Mat3::from_mat4(matrix).inverse().transpose();
        let sun_dir = self.view.sun_direction.normalize_or_zero();
        for (face_index, face) in mesh.faces.iter().enumerate() {
            if face.len() < 3 { continue; }
            let local_normal = mesh.face_normal(face);
            let world_normal = (normal_matrix * local_normal).normalize_or_zero();
            let center = mesh.face_center(face);
            let world_center = matrix.transform_point3(center);
            let mut shade = 1.0f32;
            if with_lighting {
                let sun = world_normal.dot(-sun_dir).max(0.0) * self.view.sun_intensity;
                let mut point_sum = 0.0f32;
                for light in &self.lights {
                    let to_light = light.position - world_center;
                    let distance = to_light.length().max(0.001);
                    let attenuation = (1.0 - distance / light.range.max(0.1)).max(0.0).powi(2);
                    point_sum += world_normal.dot(to_light / distance).max(0.0) * light.intensity * attenuation * 0.25;
                }
                shade = (self.view.ambient_strength + sun * 0.72 + point_sum).clamp(0.0, 2.5);
            }
            let color = [
                (object.color[0] * shade * 255.0).round().clamp(0.0, 255.0) as u8,
                (object.color[1] * shade * 255.0).round().clamp(0.0, 255.0) as u8,
                (object.color[2] * shade * 255.0).round().clamp(0.0, 255.0) as u8,
                255,
            ];
            let uvs = mesh.face_uvs_with_offsets(face_index, self.texture_mapping, &object.uv_offsets);
            if uvs.len() != face.len() { continue; }
            for tri in 1..face.len() - 1 {
                let tri_uv = [uvs[0], uvs[tri], uvs[tri + 1]];
                let pts = tri_uv.map(|uv| egui::pos2(uv.x * (size - 1) as f32, (1.0 - uv.y) * (size - 1) as f32));
                let min_x = pts.iter().map(|p| p.x.floor() as i32).min().unwrap_or(0).clamp(0, size as i32 - 1);
                let max_x = pts.iter().map(|p| p.x.ceil() as i32).max().unwrap_or(0).clamp(0, size as i32 - 1);
                let min_y = pts.iter().map(|p| p.y.floor() as i32).min().unwrap_or(0).clamp(0, size as i32 - 1);
                let max_y = pts.iter().map(|p| p.y.ceil() as i32).max().unwrap_or(0).clamp(0, size as i32 - 1);
                let edge = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| (c.x-a.x)*(b.y-a.y) - (c.y-a.y)*(b.x-a.x);
                let area = edge(pts[0], pts[1], pts[2]);
                if area.abs() < 1.0e-6 { continue; }
                for y in min_y..=max_y {
                    for x in min_x..=max_x {
                        let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = edge(pts[1], pts[2], p) / area;
                        let w1 = edge(pts[2], pts[0], p) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1.0e-4 && w1 >= -1.0e-4 && w2 >= -1.0e-4 {
                            image.put_pixel(x as u32, y as u32, Rgba(color));
                        }
                    }
                }
            }
        }
        image.save(path).map_err(|e| format!("Could not save baked texture: {e}"))
    }

    /// Execute the deliberately small, scene-only Equinox Script language.
    /// It cannot access the filesystem, network, shell or operating system.
    pub fn run_script_source(&mut self, source: &str, source_name: &str) {
        #[derive(Clone)]
        enum Op {
            Cube(String), Plane(String), Sphere(String), Cylinder(String),
            SelectAll, SelectNone, Move(Vec3), Scale(Vec3), Rotate(Vec3),
            Color([f32; 3]), DeleteSelected,
        }

        let mut ops = Vec::new();
        for (line_no, raw) in source.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() { continue; }
            let parts: Vec<&str> = line.split_whitespace().collect();
            let parse3 = || -> Result<Vec3, String> {
                if parts.len() != 4 {
                    return Err("expected three numeric arguments".into());
                }
                let x = parts[1].parse::<f32>().map_err(|_| "invalid X value")?;
                let y = parts[2].parse::<f32>().map_err(|_| "invalid Y value")?;
                let z = parts[3].parse::<f32>().map_err(|_| "invalid Z value")?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err("values must be finite".into());
                }
                Ok(Vec3::new(x, y, z))
            };

            let parsed: Result<Op, String> = match parts[0].to_ascii_lowercase().as_str() {
                "cube" => Ok(Op::Cube(parts.get(1).copied().unwrap_or("Cube").to_string())),
                "plane" => Ok(Op::Plane(parts.get(1).copied().unwrap_or("Plane").to_string())),
                "sphere" | "uv_sphere" => Ok(Op::Sphere(parts.get(1).copied().unwrap_or("Sphere").to_string())),
                "cylinder" => Ok(Op::Cylinder(parts.get(1).copied().unwrap_or("Cylinder").to_string())),
                "select" if parts.get(1).map(|v| *v == "all").unwrap_or(false) => Ok(Op::SelectAll),
                "select" if parts.get(1).map(|v| *v == "none").unwrap_or(false) => Ok(Op::SelectNone),
                "move" => parse3().map(Op::Move),
                "scale" => parse3().map(Op::Scale),
                "rotate" => parse3().map(Op::Rotate),
                "color" => parse3().map(|v| Op::Color([
                    v.x.clamp(0.0, 1.0), v.y.clamp(0.0, 1.0), v.z.clamp(0.0, 1.0),
                ])),
                "delete_selected" if parts.len() == 1 => Ok(Op::DeleteSelected),
                "select" => Err("use 'select all' or 'select none'".into()),
                cmd => Err(format!("unknown command '{cmd}'")),
            };

            match parsed {
                Ok(op) => ops.push(op),
                Err(error) => {
                    self.script_output = format!("{source_name}: line {}: {error}", line_no + 1);
                    return;
                }
            }
        }

        if ops.is_empty() {
            self.script_output = "No commands to run.".into();
            return;
        }

        // Parse the entire script before touching the scene, so syntax errors are atomic.
        self.push_undo();
        let mut created = 0usize;
        let mut changed = 0usize;
        for op in ops {
            match op {
                Op::Cube(name) => { self.add_object(&name, Mesh::cube()); created += 1; }
                Op::Plane(name) => { self.add_object(&name, Mesh::plane()); created += 1; }
                Op::Sphere(name) => { self.add_object(&name, Mesh::uv_sphere(24, 12)); created += 1; }
                Op::Cylinder(name) => { self.add_object(&name, Mesh::cylinder(24)); created += 1; }
                Op::SelectAll => { for object in &mut self.objs { object.selected = true; } changed += 1; }
                Op::SelectNone => { for object in &mut self.objs { object.selected = false; } changed += 1; }
                Op::Move(delta) => { for object in self.objs.iter_mut().filter(|object| object.selected) { object.pos += delta; changed += 1; } }
                Op::Scale(factor) => { for object in self.objs.iter_mut().filter(|object| object.selected) { object.scale *= factor; object.touch(); changed += 1; } }
                Op::Rotate(degrees) => {
                    let q = Quat::from_euler(glam::EulerRot::XYZ, degrees.x.to_radians(), degrees.y.to_radians(), degrees.z.to_radians());
                    for object in self.objs.iter_mut().filter(|object| object.selected) { object.rot = (q * object.rot).normalize(); object.touch(); changed += 1; }
                }
                Op::Color(rgb) => { for object in self.objs.iter_mut().filter(|object| object.selected) { object.color = rgb; changed += 1; } }
                Op::DeleteSelected => {
                    let before = self.objs.len();
                    self.objs.retain(|object| !object.selected);
                    changed += before - self.objs.len();
                    self.active = if self.objs.is_empty() { None } else { Some(self.objs.len() - 1) };
                }
            }
        }
        self.uploaded.clear();
        self.script_output = format!("{source_name}: completed. Created {created} object(s); {changed} operation(s) applied.");
        self.status = "Script completed".into();
    }

    pub fn add_object(&mut self, name: &str, mesh: Mesh) {
        for o in &mut self.objs {
            o.selected = false;
        }
        let id = self.next_id;
        self.next_id += 1;
        let sel = Selection::new(&mesh);
        let uv_offsets = mesh.faces.iter().map(|f| vec![Vec2::ZERO; f.len()]).collect();
        self.objs.push(Object {
            id,
            name: format!("{}.{:03}", name, id),
            mesh,
            sel,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            mods: Vec::new(),
            smooth: false,
            color: [0.70, 0.73, 0.72],
            uv_offsets,
            visible: true,
            selected: true,
            rev_geo: 1,
            rev_ov: 1,
        });
        self.active = Some(self.objs.len() - 1);
        self.selected_light = None;
        self.camera_selected = false;
    }

    // -------- undo
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            objs: self.objs.clone(),
            active: self.active,
            lights: self.lights.clone(),
            selected_light: self.selected_light,
            scene_camera: self.scene_camera.clone(),
            camera_selected: self.camera_selected,
        }
    }
    pub fn push_undo(&mut self) {
        let s = self.snapshot();
        self.undo.push(s);
        let cap = self.settings.undo_steps.max(1);
        if self.undo.len() > cap {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn restore(&mut self, s: Snapshot) {
        self.objs = s.objs;
        self.active = s.active.filter(|&i| i < self.objs.len());
        self.lights = s.lights;
        self.scene_camera = s.scene_camera;
        self.selected_light = s.selected_light.filter(|&index| index < self.lights.len());
        self.camera_selected = s.camera_selected && self.selected_light.is_none();
        for o in &mut self.objs {
            o.touch();
        }
        if self.active.is_none() {
            self.mode = Mode::Object;
        }
    }
    pub fn do_undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            let cur = self.snapshot();
            self.redo.push(cur);
            self.modal = Modal::None;
            self.restore(s);
        }
    }
    pub fn do_redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let cur = self.snapshot();
            self.undo.push(cur);
            self.modal = Modal::None;
            self.restore(s);
        }
    }

    pub fn set_mode(&mut self, m: Mode) {
        if m == Mode::Edit && self.active.is_none() {
            return;
        }
        let entering_edit = self.mode != Mode::Edit && m == Mode::Edit;
        self.mode = m;
        self.modal = Modal::None;
        if let Some(i) = self.active {
            let sm = self.sel_mode;
            let o = &mut self.objs[i];
            o.sel.resize_to(&o.mesh);
            // Blender-like first entry: keep a useful selection so the move gizmo is visible immediately.
            if entering_edit && !o.sel.any() { o.sel.select_all(&o.mesh, sm); }
            o.sel.flush(&o.mesh, sm);
        }
        for o in &mut self.objs {
            o.rev_ov += 1;
        }
    }
    pub fn set_sel_mode(&mut self, sm: SelMode) {
        self.sel_mode = sm;
        if let Some(i) = self.active {
            let o = &mut self.objs[i];
            o.sel.flush(&o.mesh, sm);
            o.rev_ov += 1;
        }
    }

    pub fn subsurf_cap(&self) -> u8 {
        if self.settings.low_end && !matches!(self.modal, Modal::None) { 0 } else { self.settings.max_view_subsurf }
    }

    // -------- GPU sync
    pub fn sync_gpu(&mut self) {
        let cap = self.subsurf_cap();
        // Keep corner-UV arrays aligned after topology-changing operations. When a topology
        // edit changes face counts, regenerate offsets rather than applying them to wrong corners.
        for object in &mut self.objs {
            let valid = object.uv_offsets.len() == object.mesh.faces.len()
                && object.uv_offsets.iter().zip(&object.mesh.faces).all(|(uv, face)| uv.len() == face.len());
            if !valid {
                object.uv_offsets = object.mesh.faces.iter().map(|face| vec![Vec2::ZERO; face.len()]).collect();
                object.rev_geo += 1;
            }
        }
        let mut g = self.gpu.lock().unwrap();
        let live: HashSet<u64> = self.objs.iter().map(|o| o.id).collect();
        let dead: Vec<u64> = self.uploaded.keys().filter(|k| !live.contains(k)).copied().collect();
        for d in dead {
            self.uploaded.remove(&d);
            g.pending.push(render::Upload { id: d, remove: true, ..Default::default() });
        }
        let verts_on = self.settings.overlay_verts;
        let max_pts = self.settings.max_overlay_verts;
        for (idx, o) in self.objs.iter().enumerate() {
            let up = self.uploaded.get(&o.id).copied().unwrap_or((u64::MAX, u64::MAX));
            let editing = self.mode == Mode::Edit && Some(idx) == self.active;
            let mut u = render::Upload { id: o.id, ..Default::default() };
            if up.0 != o.rev_geo {
                let ev = evaluate(&o.mesh, &o.mods, cap);
                let offsets = if ev.faces.as_slice() == o.mesh.faces.as_slice() { o.uv_offsets.as_slice() } else { &[] };
                u.solid = Some(ev.build_solid_mapped_with_offsets(o.smooth, self.texture_mapping, offsets));
                u.wire = Some(ev.build_wire());
            }
            if up.1 != o.rev_ov || (up.0 != o.rev_geo && editing) {
                u.overlay = Some(if editing {
                    build_overlay(&o.mesh, &o.sel, self.sel_mode, verts_on && o.mesh.verts.len() <= max_pts)
                } else {
                    (Vec::new(), Vec::new(), Vec::new())
                });
            }
            if u.solid.is_some() || u.overlay.is_some() {
                g.pending.push(u);
            }
            self.uploaded.insert(o.id, (o.rev_geo, o.rev_ov));
        }
    }

    fn default_autosave_path() -> std::path::PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("APPDATA").map(std::path::PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        base.join("Equinox").join("autosave").join("equinox_autosave.json")
    }

    fn modifier_to_json(md: &Modifier) -> serde_json::Value {
        use serde_json::json;
        let kind = match &md.kind {
            ModKind::Mirror { axes, merge } => json!({"type":"mirror","axes":axes,"merge":merge}),
            ModKind::Subsurf { levels } => json!({"type":"subsurf","levels":levels}),
            ModKind::Decimate { ratio } => json!({"type":"decimate","ratio":ratio}),
            ModKind::Smooth { iterations, factor } => json!({"type":"smooth","iterations":iterations,"factor":factor}),
            ModKind::Bevel { width } => json!({"type":"bevel","width":width}),
            ModKind::FillHoles => json!({"type":"fill_holes"}),
        };
        json!({"enabled":md.enabled,"kind":kind})
    }

    fn modifier_from_json(v: &serde_json::Value) -> Option<Modifier> {
        let kind_v = v.get("kind")?;
        let kind = match kind_v.get("type")?.as_str()? {
            "mirror" => ModKind::Mirror {
                axes: [0,1,2].map(|i| kind_v.get("axes").and_then(|a| a.get(i)).and_then(|x| x.as_bool()).unwrap_or(i==0)),
                merge: kind_v.get("merge").and_then(|x| x.as_f64()).unwrap_or(0.001) as f32,
            },
            "subsurf" => ModKind::Subsurf { levels: kind_v.get("levels").and_then(|x| x.as_u64()).unwrap_or(1) as u8 },
            "decimate" => ModKind::Decimate { ratio: kind_v.get("ratio").and_then(|x| x.as_f64()).unwrap_or(0.5) as f32 },
            "smooth" => ModKind::Smooth { iterations: kind_v.get("iterations").and_then(|x| x.as_u64()).unwrap_or(5) as u32, factor: kind_v.get("factor").and_then(|x| x.as_f64()).unwrap_or(0.5) as f32 },
            "bevel" => ModKind::Bevel { width: kind_v.get("width").and_then(|x| x.as_f64()).unwrap_or(0.1) as f32 },
            "fill_holes" => ModKind::FillHoles,
            _ => return None,
        };
        Some(Modifier { kind, enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true) })
    }

    fn save_autosave(&mut self) {
        use serde_json::json;
        let objects: Vec<serde_json::Value> = self.objs.iter().map(|o| {
            let verts: Vec<[f32;3]> = o.mesh.verts.iter().map(|v| [v.x,v.y,v.z]).collect();
            let edges: Vec<[u32;2]> = o.sel.e.iter().map(|e| [e.0,e.1]).collect();
            json!({
                "id":o.id, "name":o.name, "verts":verts, "faces":&o.mesh.faces,
                "pos":[o.pos.x,o.pos.y,o.pos.z], "rot":[o.rot.x,o.rot.y,o.rot.z,o.rot.w],
                "scale":[o.scale.x,o.scale.y,o.scale.z], "smooth":o.smooth,
                "color":o.color, "visible":o.visible, "selected":o.selected,
                "sel_v":o.sel.v, "sel_f":o.sel.f, "sel_e":edges,
                "uv_offsets":o.uv_offsets.iter().map(|face| face.iter().map(|uv| [uv.x, uv.y]).collect::<Vec<_>>()).collect::<Vec<_>>(),
                "mods":o.mods.iter().map(Self::modifier_to_json).collect::<Vec<_>>()
            })
        }).collect();
        let value = json!({
            "version": 1,
            "active": self.active,
            "next_id": self.next_id,
            "texture_path": self.texture_path,
            "texture_mapping": format!("{:?}", self.texture_mapping),
            "lights": self.lights.iter().map(|l| json!({"name":l.name,"kind":l.kind.name(),"position":[l.position.x,l.position.y,l.position.z],"rotation":[l.rotation.x,l.rotation.y,l.rotation.z,l.rotation.w],"color":l.color,"intensity":l.intensity,"range":l.range,"size":l.size,"spot_angle":l.spot_angle,"cast_shadows":l.cast_shadows,"visible":l.visible})).collect::<Vec<_>>(),
            "scene_camera": {"name":self.scene_camera.name,"position":[self.scene_camera.position.x,self.scene_camera.position.y,self.scene_camera.position.z],"rotation":[self.scene_camera.rotation.x,self.scene_camera.rotation.y,self.scene_camera.rotation.z,self.scene_camera.rotation.w],"lens_mm":self.scene_camera.lens_mm,"orthographic":self.scene_camera.orthographic,"ortho_scale":self.scene_camera.ortho_scale,"clip_start":self.scene_camera.clip_start,"clip_end":self.scene_camera.clip_end,"active":self.scene_camera.active,"visible":self.scene_camera.visible},
            "objects": objects
        });
        let result = (|| -> std::io::Result<()> {
            if let Some(parent) = self.autosave_path.parent() { std::fs::create_dir_all(parent)?; }
            let bytes = serde_json::to_vec(&value).map_err(std::io::Error::other)?;
            let tmp = self.autosave_path.with_extension("json.tmp");
            let backup = self.autosave_path.with_extension("json.bak");
            std::fs::write(&tmp, bytes)?;
            if self.autosave_path.exists() {
                let _ = std::fs::remove_file(&backup);
                std::fs::rename(&self.autosave_path, &backup)?;
                if let Err(error) = std::fs::rename(&tmp, &self.autosave_path) {
                    let _ = std::fs::rename(&backup, &self.autosave_path);
                    let _ = std::fs::remove_file(&tmp);
                    return Err(error);
                }
                let _ = std::fs::remove_file(&backup);
            } else {
                std::fs::rename(&tmp, &self.autosave_path)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.status = "Autosaved".into(),
            Err(e) => self.status = format!("Autosave failed: {e}"),
        }
        self.last_autosave = std::time::Instant::now();
    }

    fn load_autosave(&mut self) -> bool {
        let Ok(data) = std::fs::read(&self.autosave_path) else { return false; };
        let Ok(root) = serde_json::from_slice::<serde_json::Value>(&data) else { return false; };
        let Some(items) = root.get("objects").and_then(|v| v.as_array()) else { return false; };
        if items.is_empty() { return false; }
        let vec3 = |v: &serde_json::Value, fallback: Vec3| -> Vec3 {
            let a = v.as_array();
            if let Some(a) = a { if a.len() >= 3 { return Vec3::new(a[0].as_f64().unwrap_or(fallback.x as f64) as f32, a[1].as_f64().unwrap_or(fallback.y as f64) as f32, a[2].as_f64().unwrap_or(fallback.z as f64) as f32); } }
            fallback
        };
        let mut restored = Vec::new();
        for item in items {
            let verts: Vec<Vec3> = item.get("verts").and_then(|v| v.as_array()).map(|arr| arr.iter().map(|v| vec3(v, Vec3::ZERO)).collect()).unwrap_or_default();
            let faces: Vec<Vec<u32>> = item.get("faces").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
            let mesh = Mesh { verts, faces };
            if mesh.verts.is_empty() || mesh.faces.is_empty() { continue; }
            let mut sel = Selection::new(&mesh);
            if let Some(v) = item.get("sel_v").and_then(|v| v.as_array()) { for (dst,src) in sel.v.iter_mut().zip(v) { *dst = src.as_bool().unwrap_or(false); } }
            if let Some(v) = item.get("sel_f").and_then(|v| v.as_array()) { for (dst,src) in sel.f.iter_mut().zip(v) { *dst = src.as_bool().unwrap_or(false); } }
            if let Some(v) = item.get("sel_e").and_then(|v| v.as_array()) { for e in v { if let Some(a)=e.get(0).and_then(|x|x.as_u64()) { if let Some(b)=e.get(1).and_then(|x|x.as_u64()) { sel.e.insert(crate::mesh::ekey(a as u32,b as u32)); } } } }
            let rot = item.get("rot").and_then(|v| v.as_array()).filter(|a| a.len() >= 4).map(|a| Quat::from_xyzw(a[0].as_f64().unwrap_or(0.0) as f32,a[1].as_f64().unwrap_or(0.0) as f32,a[2].as_f64().unwrap_or(0.0) as f32,a[3].as_f64().unwrap_or(1.0) as f32)).unwrap_or(Quat::IDENTITY);
            let color = item.get("color").and_then(|v| serde_json::from_value::<[f32;3]>(v.clone()).ok()).unwrap_or([0.7,0.73,0.72]);
            let mods = item.get("mods").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(Self::modifier_from_json).collect()).unwrap_or_default();
            let uv_offsets = item.get("uv_offsets").and_then(|v| serde_json::from_value::<Vec<Vec<[f32; 2]>>>(v.clone()).ok())
                .map(|faces| faces.into_iter().map(|f| f.into_iter().map(|uv| Vec2::new(uv[0], uv[1])).collect()).collect())
                .unwrap_or_else(|| mesh.faces.iter().map(|f| vec![Vec2::ZERO; f.len()]).collect());
            restored.push(Object {
                id:item.get("id").and_then(|v|v.as_u64()).unwrap_or(restored.len() as u64+1),
                name:item.get("name").and_then(|v|v.as_str()).unwrap_or("Recovered").to_owned(),
                mesh, sel, pos:vec3(&item["pos"],Vec3::ZERO), rot, scale:vec3(&item["scale"],Vec3::ONE),
                mods, smooth:item.get("smooth").and_then(|v|v.as_bool()).unwrap_or(false), color,
                uv_offsets,
                visible:item.get("visible").and_then(|v|v.as_bool()).unwrap_or(true),
                selected:item.get("selected").and_then(|v|v.as_bool()).unwrap_or(false), rev_geo:1, rev_ov:1,
            });
        }
        if restored.is_empty() { return false; }
        self.next_id = root.get("next_id").and_then(|v|v.as_u64()).unwrap_or_else(|| restored.iter().map(|o|o.id).max().unwrap_or(0)+1);
        self.objs = restored;
        self.active = root.get("active").and_then(|v|v.as_u64()).map(|i|i as usize).filter(|&i|i<self.objs.len()).or(Some(0));
        if let Some(mapping) = root.get("texture_mapping").and_then(|v| v.as_str()) {
            self.texture_mapping = match mapping {
                "PlanarXY" => mesh::TextureMapping::PlanarXY,
                "PlanarXZ" => mesh::TextureMapping::PlanarXZ,
                "PlanarYZ" => mesh::TextureMapping::PlanarYZ,
                "Spherical" => mesh::TextureMapping::Spherical,
                "Cylindrical" => mesh::TextureMapping::Cylindrical,
                "Front" => mesh::TextureMapping::Front,
                "Top" => mesh::TextureMapping::Top,
                "Side" => mesh::TextureMapping::Side,
                "Triplanar" => mesh::TextureMapping::Triplanar,
                _ => mesh::TextureMapping::Box,
            };
        }
        self.lights = root.get("lights").and_then(|v| v.as_array()).map(|items| items.iter().filter_map(|item| {
            let position = vec3(item.get("position")?, Vec3::new(2.0,2.0,3.0));
            let color = item.get("color").and_then(|v| serde_json::from_value::<[f32;3]>(v.clone()).ok()).unwrap_or([1.0,0.86,0.68]);
            let rotation = item.get("rotation").and_then(|v| v.as_array()).filter(|a| a.len() >= 4).map(|a| Quat::from_xyzw(a[0].as_f64().unwrap_or(0.0) as f32,a[1].as_f64().unwrap_or(0.0) as f32,a[2].as_f64().unwrap_or(0.0) as f32,a[3].as_f64().unwrap_or(1.0) as f32)).unwrap_or(Quat::IDENTITY);
            let kind = match item.get("kind").and_then(|v|v.as_str()).unwrap_or("Point") { "Sun" => LightKind::Sun, "Spot" => LightKind::Spot, "Area" => LightKind::Area, _ => LightKind::Point };
            Some(SceneLight { name: item.get("name").and_then(|v|v.as_str()).unwrap_or("Point Light").to_string(), kind, position, rotation, color, intensity: item.get("intensity").and_then(|v|v.as_f64()).unwrap_or(3.0) as f32, range: item.get("range").and_then(|v|v.as_f64()).unwrap_or(8.0) as f32, size: item.get("size").and_then(|v|v.as_f64()).unwrap_or(0.25) as f32, spot_angle: item.get("spot_angle").and_then(|v|v.as_f64()).unwrap_or(0.785) as f32, cast_shadows: item.get("cast_shadows").and_then(|v|v.as_bool()).unwrap_or(true), visible: item.get("visible").and_then(|v|v.as_bool()).unwrap_or(true) })
        }).collect()).unwrap_or_default();
        let had_scene_camera_object = root.get("scene_camera").is_some();
        if let Some(camera) = root.get("scene_camera") {
            self.scene_camera.name = camera.get("name").and_then(|v|v.as_str()).unwrap_or("Camera").to_string();
            self.scene_camera.position = vec3(&camera["position"], self.scene_camera.position);
            self.scene_camera.rotation = camera.get("rotation").and_then(|v|v.as_array()).filter(|a|a.len()>=4).map(|a|Quat::from_xyzw(a[0].as_f64().unwrap_or(0.0) as f32,a[1].as_f64().unwrap_or(0.0) as f32,a[2].as_f64().unwrap_or(0.0) as f32,a[3].as_f64().unwrap_or(1.0) as f32)).unwrap_or(self.scene_camera.rotation);
            self.scene_camera.lens_mm = camera.get("lens_mm").and_then(|v|v.as_f64()).unwrap_or(50.0) as f32;
            self.scene_camera.orthographic = camera.get("orthographic").and_then(|v|v.as_bool()).unwrap_or(false);
            self.scene_camera.ortho_scale = camera.get("ortho_scale").and_then(|v|v.as_f64()).unwrap_or(10.0) as f32;
            self.scene_camera.clip_start = camera.get("clip_start").and_then(|v|v.as_f64()).unwrap_or(0.05) as f32;
            self.scene_camera.clip_end = camera.get("clip_end").and_then(|v|v.as_f64()).unwrap_or(1000.0) as f32;
            self.scene_camera.active = camera.get("active").and_then(|v|v.as_bool()).unwrap_or(true);
            self.scene_camera.visible = camera.get("visible").and_then(|v|v.as_bool()).unwrap_or(true);
        }
        if !had_scene_camera_object && !self.lights.iter().any(|light| light.kind == LightKind::Sun) {
            self.add_default_scene_sun();
        }
        if let Some(path) = root.get("texture_path").and_then(|v| v.as_str()) {
            let path = path.to_owned();
            if !path.is_empty() && std::path::Path::new(&path).exists() {
                let _ = self.load_texture_file(&path);
            }
        }
        self.status = "Recovered autosaved scene".into();
        true
    }

    pub fn load_texture_file(&mut self, path: &str) -> Result<(), String> {
        let image = image::open(path).map_err(|e| format!("Could not load texture: {e}"))?.to_rgba8();
        let (width,height) = image.dimensions();
        let pixels = image.into_raw();
        self.gpu.lock().map_err(|_| "GPU queue unavailable".to_string())?.texture_upload = Some(render::TextureUpload { width, height, rgba: pixels });
        self.texture_path = path.to_string();
        self.texture_preview = None;
        self.texture_status = format!("Loaded texture: {} × {}", width, height);
        for o in &mut self.objs { o.rev_geo += 1; }
        Ok(())
    }

    // -------- OBJ import / export (Blender default axes: Y up, -Z forward)
    pub fn export_obj(&mut self, path: &str) -> std::io::Result<()> {
        use std::fmt::Write;
        let path_obj = std::path::Path::new(path);
        let stem = path_obj.file_stem().and_then(|s| s.to_str()).unwrap_or("equinox_model");
        let parent = path_obj.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
        let mtl_name = format!("{stem}.mtl");
        let tex_name = format!("{stem}_basecolor.png");
        let mut s = format!("# exported by Equinox\nmtllib {mtl_name}\n");
        let mut mtl = String::from("# Materials exported by Equinox\n");
        let mut base = 1usize;
        let mut uv_base = 1usize;
        for (oi, o) in self.objs.iter().filter(|o| o.visible).enumerate() {
            let mat = format!("material_{oi}");
            let _ = writeln!(mtl, "newmtl {mat}\nKd {} {} {}\nKa 0.05 0.05 0.05\nKs 0.08 0.08 0.08\nNs 24\nd 1.0\nmap_Kd {tex_name}\n", o.color[0], o.color[1], o.color[2]);
            let ev = evaluate(&o.mesh, &o.mods, 8);
            let bounds = ev.bounds();
            let m = o.matrix();
            let _ = writeln!(s, "o {}\nusemtl {mat}", o.name);
            for v in &ev.verts {
                let p = m.transform_point3(*v);
                let _ = writeln!(s, "v {} {} {}", p.x, p.z, -p.y);
            }
            for (face_index, f) in ev.faces.iter().enumerate() {
                if f.len() < 3 { continue; }
                let n = ev.face_normal(f);
                for (corner, &i) in f.iter().enumerate() {
                    let p = ev.verts[i as usize];
                    let uv_offset = if ev.faces.as_slice() == o.mesh.faces.as_slice() {
                        o.uv_offsets.get(face_index).and_then(|face| face.get(corner)).copied().unwrap_or(Vec2::ZERO)
                    } else { Vec2::ZERO };
                    let uv = mapped_uv(p, n, bounds, self.texture_mapping) + uv_offset;
                    let _ = writeln!(s, "vt {} {}", uv.x, uv.y);
                }
                let _ = write!(s, "f");
                for (corner, &i) in f.iter().enumerate() {
                    let _ = write!(s, " {}/{}", i as usize + base, uv_base + corner);
                }
                let _ = writeln!(s);
                uv_base += f.len();
            }
            base += ev.verts.len();
        }
        std::fs::write(parent.join(&mtl_name), mtl)?;
        let texture_png = if !self.texture_path.is_empty() && std::path::Path::new(&self.texture_path).exists() {
            let image = image::open(&self.texture_path).map_err(|e| std::io::Error::other(e.to_string()))?;
            let mut bytes = std::io::Cursor::new(Vec::new());
            image.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| std::io::Error::other(e.to_string()))?;
            bytes.into_inner()
        } else { include_bytes!("../assets/equinox_checker.png").to_vec() };
        std::fs::write(parent.join(&tex_name), texture_png)?;
        std::fs::write(path, s)
    }
    pub fn import_obj(&mut self, path: &str) -> Result<(), String> {
        let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut m = Mesh::default();
        for line in txt.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("v") => {
                    let c: Vec<f32> = it.take(3).filter_map(|x| x.parse().ok()).collect();
                    if c.len() == 3 {
                        m.verts.push(Vec3::new(c[0], -c[2], c[1]));
                    }
                }
                Some("f") => {
                    let n = m.verts.len() as i64;
                    let f: Vec<u32> = it
                        .filter_map(|t| t.split('/').next()?.parse::<i64>().ok())
                        .map(|i| if i < 0 { (n + i) as u32 } else { (i - 1) as u32 })
                        .collect();
                    if f.len() >= 3 && f.iter().all(|&i| (i as usize) < m.verts.len()) {
                        m.faces.push(f);
                    }
                }
                _ => {}
            }
        }
        if m.faces.is_empty() {
            return Err("no faces found".into());
        }
        self.push_undo();
        let name = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported").to_string();
        self.add_object(&name, m);
        Ok(())
    }

    pub fn import_model(&mut self, path: &str) -> Result<(), String> {
        let ext = std::path::Path::new(path).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "obj" => self.import_obj(path),
            "stl" => {
                let mesh = formats::import_stl(path)?;
                self.push_undo(); let name = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported_STL").to_string(); self.add_object(&name, mesh); Ok(())
            }
            "ply" => {
                let mesh = formats::import_ply(path)?;
                self.push_undo(); let name = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported_PLY").to_string(); self.add_object(&name, mesh); Ok(())
            }
            "gltf" | "glb" => {
                let mesh = formats::import_gltf(path)?;
                self.push_undo();
                let name = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Imported glTF").to_string();
                self.add_object(&name, mesh);
                Ok(())
            },
            _ => Err("Supported import formats: .obj, .stl, ASCII .ply, .gltf and .glb".into()),
        }
    }

    pub fn export_model(&mut self, path: &str) -> Result<(), String> {
        let ext = std::path::Path::new(path).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "obj" => self.export_obj(path).map_err(|e| e.to_string()),
            "stl" => formats::export_stl(&self.objs, path),
            "ply" => formats::export_ply(&self.objs, path),
            "gltf" => formats::export_gltf(&self.objs, path, self.texture_mapping, &self.texture_path),
            "glb" => formats::export_glb(&self.objs, path, self.texture_mapping, &self.texture_path),
            _ => Err("Supported export formats: .obj, .stl, .ply and .gltf".into()),
        }
    }
}

impl Selection {
    pub fn resize_to(&mut self, m: &Mesh) {
        self.v.resize(m.verts.len(), false);
        self.f.resize(m.faces.len(), false);
    }
}

/// Edit-mode overlay buffers: (selected-face triangles, edges, points); pos(3)+rgba(4)
pub fn build_overlay(m: &Mesh, sel: &Selection, mode: SelMode, points: bool) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let orange = [1.0, 0.6, 0.1, 1.0];
    let face_col = [1.0, 0.6, 0.1, 0.30];
    let black = [0.02, 0.02, 0.02, 0.9];
    let mut tris = Vec::new();
    for (i, f) in m.faces.iter().enumerate() {
        if sel.f.get(i).copied().unwrap_or(false) {
            for j in 1..f.len().saturating_sub(1) {
                for k in [0, j, j + 1] {
                    let p = m.verts[f[k] as usize];
                    tris.extend_from_slice(&[p.x, p.y, p.z]);
                    tris.extend_from_slice(&face_col);
                }
            }
        }
    }
    let mut lines = Vec::new();
    for e in m.edges() {
        let c = if sel.e.contains(&e) { orange } else { black };
        for v in [e.0, e.1] {
            let p = m.verts[v as usize];
            lines.extend_from_slice(&[p.x, p.y, p.z]);
            lines.extend_from_slice(&c);
        }
    }
    let mut pts = Vec::new();
    if points {
        match mode {
            SelMode::Vert => {
                for (i, p) in m.verts.iter().enumerate() {
                    let c = if sel.v.get(i).copied().unwrap_or(false) { orange } else { black };
                    pts.extend_from_slice(&[p.x, p.y, p.z]);
                    pts.extend_from_slice(&c);
                }
            }
            SelMode::Face => {
                for (i, f) in m.faces.iter().enumerate() {
                    let c = if sel.f.get(i).copied().unwrap_or(false) { orange } else { black };
                    let p = m.face_center(f);
                    pts.extend_from_slice(&[p.x, p.y, p.z]);
                    pts.extend_from_slice(&c);
                }
            }
            SelMode::Edge => {}
        }
    }
    (tris, lines, pts)
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.settings.autosave_enabled { self.save_autosave(); }
        if let Ok(s) = serde_json::to_string(&self.settings) {
            storage.set_string("settings", s);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.settings.autosave_enabled && self.last_autosave.elapsed().as_secs() >= self.settings.autosave_interval_secs.max(30) as u64 {
            self.save_autosave();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if !ctx.wants_keyboard_input() {
            let open_docs = ctx.input(|i| i.key_pressed(egui::Key::F1));
            let open_prefs = ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::P));
            if open_docs { self.request_documentation(ctx, None); }
            if open_prefs { self.request_preferences(ctx); }
        }
        self.panels(ctx);
    }
}

fn main() -> eframe::Result<()> {
    let icon = image::load_from_memory(include_bytes!("../assets/equinox_icon.png")).expect("Equinox icon").to_rgba8();
    let icon = egui::IconData { rgba: icon.into_raw(), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 860.0]).with_title("Equinox 0.1.0 - 3D Studio").with_icon(std::sync::Arc::new(icon)),
        depth_buffer: 24,
        multisampling: 0, // MSAA off: much cheaper on weak GPUs
        vsync: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("equinox", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
