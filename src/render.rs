//! OpenGL renderer (glow). Works on GL 2.1 / GL 3.x core / GLES 2-3 for old and weak GPUs.
use egui_glow::glow::{self, HasContext};
use glam::{Mat3, Mat4};
use std::collections::HashMap;

pub struct Buf {
    buf: glow::Buffer,
    count: i32,
}

#[derive(Default)]
pub struct GpuMesh {
    solid: Option<Buf>,
    wire: Option<Buf>,
    ov_tri: Option<Buf>,
    ov_line: Option<Buf>,
    ov_pt: Option<Buf>,
}

#[derive(Default)]
pub struct Upload {
    pub id: u64,
    pub remove: bool,
    pub solid: Option<Vec<f32>>,
    pub wire: Option<Vec<f32>>,
    /// (triangles, lines, points) with pos(3)+color(4) per vertex
    pub overlay: Option<(Vec<f32>, Vec<f32>, Vec<f32>)>,
}

pub struct TextureUpload { pub width: u32, pub height: u32, pub rgba: Vec<u8> }

#[derive(Default)]
pub struct GpuShared {
    pub pending: Vec<Upload>,
    pub texture_upload: Option<TextureUpload>,
    res: Option<Res>,
}

struct Prog {
    p: glow::Program,
    u: HashMap<&'static str, Option<glow::UniformLocation>>,
}

struct Res {
    main: Prog,
    flat: Prog,
    vao: Option<glow::VertexArray>,
    tex: glow::Texture,
    meshes: HashMap<u64, GpuMesh>,
    grid: Buf,
    embedded: bool,
}

#[derive(Clone)]
pub struct Item {
    pub id: u64,
    pub model: Mat4,
    pub color: [f32; 3],
    pub selected: bool,
    pub active: bool,
    pub editing: bool,
}

#[derive(Clone)]
pub struct PointLight {
    pub position_view: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

#[derive(Clone)]
pub struct Frame {
    pub view: Mat4,
    pub proj: Mat4,
    pub items: Vec<Item>,
    /// 0 = wireframe, 1 = solid, 2 = textured
    pub shading: u8,
    pub shader: i32,
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    pub ambient_strength: f32,
    pub point_lights: Vec<PointLight>,
    pub xray: bool,
    pub overlays: bool,
    pub backcull: bool,
    pub wire_overlay: bool,
    pub grid: bool,
}

const MAIN_VS: &str = r#"
ATTR vec3 a_pos; ATTR vec3 a_nor; ATTR vec2 a_uv;
uniform mat4 u_mvp; uniform mat4 u_mv; uniform mat3 u_nmat;
VOUT vec3 v_nor; VOUT vec2 v_uv; VOUT vec3 v_view_pos;
void main(){ v_nor = u_nmat * a_nor; v_uv = a_uv; vec4 view_pos = u_mv * vec4(a_pos, 1.0); v_view_pos = view_pos.xyz; gl_Position = u_mvp * vec4(a_pos, 1.0); }
"#;

const MAIN_FS: &str = r#"
VIN vec3 v_nor; VIN vec2 v_uv; VIN vec3 v_view_pos;
uniform vec3 u_color; uniform int u_shader; uniform float u_textured; uniform float u_alpha;
uniform vec3 u_sun_dir; uniform float u_sun_intensity; uniform float u_ambient;
uniform int u_point_count; uniform vec3 u_point_pos[4]; uniform vec3 u_point_color[4]; uniform float u_point_intensity[4]; uniform float u_point_range[4];
uniform sampler2D u_tex;
void main(){
  vec3 n = normalize(v_nor);
  if (!gl_FrontFacing) n = -n;
  vec3 albedo = u_color;
  if (u_textured > 0.5) albedo *= TEX2D(u_tex, v_uv).rgb;
  vec3 col;
  vec3 L = normalize(vec3(0.35, 0.55, 0.75));
  if (u_shader == 0) {            // Studio
    float d1 = max(dot(n, L), 0.0);
    float d2 = max(dot(n, normalize(vec3(-0.6, -0.2, 0.4))), 0.0);
    float hemi = 0.5 + 0.5 * n.y;
    col = albedo * (0.20 + 0.22 * hemi + 0.62 * d1 + 0.25 * d2);
  } else if (u_shader == 1) {     // Matcap-like
    vec3 Lm = normalize(vec3(-0.35, 0.5, 0.8));
    float d = max(dot(n, Lm), 0.0);
    float rim = pow(1.0 - max(n.z, 0.0), 3.0);
    vec3 r = reflect(vec3(0.0, 0.0, -1.0), n);
    float spec = pow(max(dot(r, Lm), 0.0), 24.0);
    col = albedo * (0.30 + 0.62 * d) + vec3(0.35 * spec) + vec3(0.12 * rim);
  } else if (u_shader == 2) {     // Toon
    float d = max(dot(n, L), 0.0);
    float b = d > 0.75 ? 1.0 : (d > 0.4 ? 0.7 : (d > 0.1 ? 0.48 : 0.32));
    col = albedo * b;
    col = mix(col, vec3(0.0), (1.0 - smoothstep(0.12, 0.28, n.z)) * 0.85);
  } else if (u_shader == 3) {     // Normals
    col = n * 0.5 + 0.5;
  } else if (u_shader == 4) {     // Unlit
    col = albedo;
  } else {                        // Cinematic: fast real-time soft-light material preview
    vec3 light_dir = normalize(u_sun_dir);
    vec3 view_dir = vec3(0.0, 0.0, 1.0);
    vec3 half_dir = normalize(light_dir + view_dir);
    float ndl = max(dot(n, light_dir), 0.0);
    float roughness = 0.38;
    float exponent = mix(96.0, 10.0, roughness);
    float spec = pow(max(dot(n, half_dir), 0.0), exponent) * (1.0 - roughness * 0.55);
    float fresnel = pow(1.0 - max(dot(n, view_dir), 0.0), 5.0);
    float hemi = 0.5 + 0.5 * n.z;
    vec3 diffuse = albedo * (u_ambient * (0.55 + 0.45 * hemi) + u_sun_intensity * ndl * 0.88);
    for (int i = 0; i < 4; ++i) {
      if (i < u_point_count) {
        vec3 to_light = u_point_pos[i] - v_view_pos;
        float distance_to_light = max(length(to_light), 0.001);
        float attenuation = pow(max(1.0 - distance_to_light / max(u_point_range[i], 0.1), 0.0), 2.0);
        float lambert = max(dot(n, to_light / distance_to_light), 0.0);
        diffuse += albedo * u_point_color[i] * u_point_intensity[i] * lambert * attenuation * 0.25;
      }
    }
    vec3 reflected = vec3(0.72, 0.80, 0.92) * spec * (0.18 + fresnel * 0.42);
    col = diffuse + reflected;
    col = col / (col + vec3(1.0));
    col = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
  }
  OUTC = vec4(col, u_alpha);
}
"#;

const FLAT_VS: &str = r#"
ATTR vec3 a_pos; ATTR vec4 a_col;
uniform mat4 u_mvp; uniform float u_psize; uniform float u_bias;
VOUT vec4 v_col;
void main(){ v_col = a_col; gl_Position = u_mvp * vec4(a_pos, 1.0); gl_Position.z -= u_bias * gl_Position.w; gl_PointSize = u_psize; }
"#;

const FLAT_FS: &str = "VIN vec4 v_col;\nvoid main(){ OUTC = v_col; }\n";

fn preludes(gl: &glow::Context) -> (String, String) {
    let v = gl.version();
    let (head, modern) = if v.is_embedded {
        if v.major >= 3 { ("#version 300 es\nprecision mediump float;\nprecision mediump int;\n", true) } else { ("#version 100\nprecision mediump float;\nprecision mediump int;\n", false) }
    } else if v.major > 3 || (v.major == 3 && v.minor >= 1) {
        ("#version 140\n", true)
    } else if v.major == 3 {
        ("#version 130\n", true)
    } else {
        ("#version 120\n", false)
    };
    if modern {
        (
            format!("{head}#define ATTR in\n#define VOUT out\n"),
            format!("{head}#define VIN in\n#define TEX2D texture\nout vec4 frag_color;\n#define OUTC frag_color\n"),
        )
    } else {
        (
            format!("{head}#define ATTR attribute\n#define VOUT varying\n"),
            format!("{head}#define VIN varying\n#define TEX2D texture2D\n#define OUTC gl_FragColor\n"),
        )
    }
}

unsafe fn make_prog(gl: &glow::Context, vs: &str, fs: &str, attribs: &[(u32, &str)], uniforms: &[&'static str]) -> Prog {
    let (vp, fp) = preludes(gl);
    let p = gl.create_program().expect("program");
    let mut shaders = Vec::new();
    for (ty, src) in [(glow::VERTEX_SHADER, format!("{vp}{vs}")), (glow::FRAGMENT_SHADER, format!("{fp}{fs}"))] {
        let s = gl.create_shader(ty).expect("shader");
        gl.shader_source(s, &src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            eprintln!("shader error: {}", gl.get_shader_info_log(s));
        }
        gl.attach_shader(p, s);
        shaders.push(s);
    }
    for (loc, name) in attribs {
        gl.bind_attrib_location(p, *loc, name);
    }
    gl.link_program(p);
    if !gl.get_program_link_status(p) {
        eprintln!("link error: {}", gl.get_program_info_log(p));
    }
    for s in shaders {
        gl.detach_shader(p, s);
        gl.delete_shader(s);
    }
    let u = uniforms.iter().map(|n| (*n, gl.get_uniform_location(p, n))).collect();
    Prog { p, u }
}

unsafe fn make_buf(gl: &glow::Context, data: &[f32], stride_floats: usize) -> Option<Buf> {
    if data.is_empty() {
        return None;
    }
    let b = gl.create_buffer().ok()?;
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
    let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 4);
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
    Some(Buf { buf: b, count: (data.len() / stride_floats) as i32 })
}

unsafe fn free(gl: &glow::Context, b: &mut Option<Buf>) {
    if let Some(x) = b.take() {
        gl.delete_buffer(x.buf);
    }
}

fn grid_lines() -> Vec<f32> {
    let mut v = Vec::new();
    let mut line = |a: [f32; 3], b: [f32; 3], c: [f32; 4]| {
        v.extend_from_slice(&a);
        v.extend_from_slice(&c);
        v.extend_from_slice(&b);
        v.extend_from_slice(&c);
    };
    let g = [0.36, 0.36, 0.36, 1.0];
    // Keep the original compact viewport grid. A very large fixed grid adds
    // unnecessary line work on integrated GPUs and does not behave like a true infinite grid.
    for i in -10..=10 {
        if i == 0 {
            continue;
        }
        let f = i as f32;
        line([f, -10.0, 0.0], [f, 10.0, 0.0], g);
        line([-10.0, f, 0.0], [10.0, f, 0.0], g);
    }
    line([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.75, 0.25, 0.25, 1.0]);
    line([0.0, -10.0, 0.0], [0.0, 10.0, 0.0], [0.45, 0.7, 0.25, 1.0]);
    v
}

unsafe fn init(gl: &glow::Context) -> Res {
    let main = make_prog(
        gl, MAIN_VS, MAIN_FS,
        &[(0, "a_pos"), (1, "a_nor"), (2, "a_uv")],
        &["u_mvp", "u_mv", "u_nmat", "u_color", "u_shader", "u_textured", "u_alpha", "u_sun_dir", "u_sun_intensity", "u_ambient", "u_point_count", "u_tex"],
    );
    let flat = make_prog(gl, FLAT_VS, FLAT_FS, &[(0, "a_pos"), (1, "a_col")], &["u_mvp", "u_psize", "u_bias"]);
    let v = gl.version();
    let vao = if v.major >= 3 { gl.create_vertex_array().ok() } else { None };
    // procedural checker texture (no image files needed)
    let n = 128usize;
    let mut px = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let c = ((x / 16) + (y / 16)) % 2 == 0;
            let edge = x % 16 == 0 || y % 16 == 0;
            let (r, g, b) = if x < 16 && y < 16 { (230, 120, 90) } else if c { (205, 208, 215) } else { (120, 126, 140) };
            let k = if edge { 0.8 } else { 1.0 };
            let i = (y * n + x) * 4;
            px[i] = (r as f32 * k) as u8;
            px[i + 1] = (g as f32 * k) as u8;
            px[i + 2] = (b as f32 * k) as u8;
        }
    }
    let tex = gl.create_texture().expect("tex");
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, n as i32, n as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(&px));
    gl.generate_mipmap(glow::TEXTURE_2D);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
    let grid = make_buf(gl, &grid_lines(), 7).expect("grid");
    Res { main, flat, vao, tex, meshes: HashMap::new(), grid, embedded: v.is_embedded }
}

impl Res {
    unsafe fn bind_layout(&self, gl: &glow::Context, b: &Buf, attribs: &[(u32, i32, i32)], stride: i32) {
        if let Some(v) = self.vao {
            gl.bind_vertex_array(Some(v));
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(b.buf));
        for &(loc, size, off) in attribs {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, size, glow::FLOAT, false, stride, off);
        }
    }
    unsafe fn unbind_layout(&self, gl: &glow::Context, locs: &[u32]) {
        for &l in locs {
            gl.disable_vertex_attrib_array(l);
        }
    }
    unsafe fn draw_flat_col(&self, gl: &glow::Context, b: &Buf, mode: u32) {
        self.bind_layout(gl, b, &[(0, 3, 0), (1, 4, 12)], 28);
        gl.draw_arrays(mode, 0, b.count);
        self.unbind_layout(gl, &[0, 1]);
    }
    unsafe fn draw_wire_const(&self, gl: &glow::Context, b: &Buf, col: [f32; 4]) {
        self.bind_layout(gl, b, &[(0, 3, 0)], 12);
        gl.disable_vertex_attrib_array(1);
        gl.vertex_attrib_4_f32(1, col[0], col[1], col[2], col[3]);
        gl.draw_arrays(glow::LINES, 0, b.count);
        self.unbind_layout(gl, &[0]);
    }
}

impl GpuShared {
    pub fn draw(&mut self, gl: &glow::Context, fr: &Frame, aspect: f32) {
        unsafe {
            if self.res.is_none() {
                self.res = Some(init(gl));
            }
            let res = self.res.as_mut().unwrap();
            if let Some(upload) = self.texture_upload.take() {
                gl.bind_texture(glow::TEXTURE_2D, Some(res.tex));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, upload.width as i32, upload.height as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(upload.rgba.as_slice()));
                gl.generate_mipmap(glow::TEXTURE_2D);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            }
            for u in self.pending.drain(..) {
                if u.remove {
                    if let Some(mut m) = res.meshes.remove(&u.id) {
                        free(gl, &mut m.solid);
                        free(gl, &mut m.wire);
                        free(gl, &mut m.ov_tri);
                        free(gl, &mut m.ov_line);
                        free(gl, &mut m.ov_pt);
                    }
                    continue;
                }
                let m = res.meshes.entry(u.id).or_default();
                if let Some(d) = u.solid {
                    free(gl, &mut m.solid);
                    m.solid = make_buf(gl, &d, 8);
                }
                if let Some(d) = u.wire {
                    free(gl, &mut m.wire);
                    m.wire = make_buf(gl, &d, 3);
                }
                if let Some((t, l, p)) = u.overlay {
                    free(gl, &mut m.ov_tri);
                    free(gl, &mut m.ov_line);
                    free(gl, &mut m.ov_pt);
                    m.ov_tri = make_buf(gl, &t, 7);
                    m.ov_line = make_buf(gl, &l, 7);
                    m.ov_pt = make_buf(gl, &p, 7);
                }
            }
            let _ = aspect;
            let vp = fr.proj * fr.view;

            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            if !res.embedded {
                gl.enable(glow::PROGRAM_POINT_SIZE);
            }

            // grid
            if fr.grid {
                gl.use_program(Some(res.flat.p));
                gl.uniform_matrix_4_f32_slice(res.flat.u["u_mvp"].as_ref(), false, &vp.to_cols_array());
                gl.uniform_1_f32(res.flat.u["u_psize"].as_ref(), 1.0);
                gl.uniform_1_f32(res.flat.u["u_bias"].as_ref(), 0.0);
                res.draw_flat_col(gl, &res.grid, glow::LINES);
            }

            // solid pass
            if fr.shading > 0 {
                gl.use_program(Some(res.main.p));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(res.tex));
                gl.uniform_1_i32(res.main.u["u_tex"].as_ref(), 0);
                gl.uniform_1_i32(res.main.u["u_shader"].as_ref(), fr.shader);
                gl.uniform_1_f32(res.main.u["u_textured"].as_ref(), if fr.shading == 2 { 1.0 } else { 0.0 });
                let view_sun = (Mat3::from_mat4(fr.view) * glam::Vec3::from_array(fr.sun_dir)).normalize_or_zero();
                gl.uniform_3_f32(res.main.u["u_sun_dir"].as_ref(), view_sun.x, view_sun.y, view_sun.z);
                gl.uniform_1_f32(res.main.u["u_sun_intensity"].as_ref(), fr.sun_intensity);
                gl.uniform_1_f32(res.main.u["u_ambient"].as_ref(), fr.ambient_strength);
                gl.uniform_1_i32(res.main.u["u_point_count"].as_ref(), fr.point_lights.len().min(4) as i32);
                for (index, light) in fr.point_lights.iter().take(4).enumerate() {
                    if let Some(location) = gl.get_uniform_location(res.main.p, &format!("u_point_pos[{index}]")) {
                        gl.uniform_3_f32(Some(&location), light.position_view[0], light.position_view[1], light.position_view[2]);
                    }
                    if let Some(location) = gl.get_uniform_location(res.main.p, &format!("u_point_color[{index}]")) {
                        gl.uniform_3_f32(Some(&location), light.color[0], light.color[1], light.color[2]);
                    }
                    if let Some(location) = gl.get_uniform_location(res.main.p, &format!("u_point_intensity[{index}]")) {
                        gl.uniform_1_f32(Some(&location), light.intensity);
                    }
                    if let Some(location) = gl.get_uniform_location(res.main.p, &format!("u_point_range[{index}]")) {
                        gl.uniform_1_f32(Some(&location), light.range);
                    }
                }
                let alpha = if fr.xray { 0.35 } else { 1.0 };
                gl.uniform_1_f32(res.main.u["u_alpha"].as_ref(), alpha);
                if fr.xray {
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                    gl.depth_mask(false);
                } else if fr.backcull {
                    gl.enable(glow::CULL_FACE);
                    gl.cull_face(glow::BACK);
                }
                for it in &fr.items {
                    if let Some(b) = res.meshes.get(&it.id).and_then(|m| m.solid.as_ref()) {
                        let mv = fr.view * it.model;
                        let nm = Mat3::from_mat4(mv).inverse().transpose();
                        gl.uniform_matrix_4_f32_slice(res.main.u["u_mvp"].as_ref(), false, &(fr.proj * mv).to_cols_array());
                        gl.uniform_matrix_4_f32_slice(res.main.u["u_mv"].as_ref(), false, &mv.to_cols_array());
                        gl.uniform_matrix_3_f32_slice(res.main.u["u_nmat"].as_ref(), false, &nm.to_cols_array());
                        gl.uniform_3_f32(res.main.u["u_color"].as_ref(), it.color[0], it.color[1], it.color[2]);
                        res.bind_layout(gl, b, &[(0, 3, 0), (1, 3, 12), (2, 2, 24)], 32);
                        gl.draw_arrays(glow::TRIANGLES, 0, b.count);
                        res.unbind_layout(gl, &[0, 1, 2]);
                    }
                }
                gl.disable(glow::CULL_FACE);
                gl.depth_mask(true);
                gl.disable(glow::BLEND);
            }

            // wires and edit overlays
            gl.use_program(Some(res.flat.p));
            gl.uniform_1_f32(res.flat.u["u_psize"].as_ref(), 6.0);
            for it in &fr.items {
                let mvp = (vp * it.model).to_cols_array();
                gl.uniform_matrix_4_f32_slice(res.flat.u["u_mvp"].as_ref(), false, &mvp);
                let m = match res.meshes.get(&it.id) {
                    Some(m) => m,
                    None => continue,
                };
                let show_wire = fr.shading == 0 || (fr.wire_overlay && fr.overlays);
                if show_wire && !it.editing {
                    if let Some(w) = &m.wire {
                        let col = if it.active { [1.0, 0.72, 0.3, 1.0] } else if it.selected { [1.0, 0.55, 0.1, 1.0] } else if fr.shading == 0 { [0.05, 0.05, 0.05, 1.0] } else { [0.0, 0.0, 0.0, 0.35] };
                        if fr.shading != 0 {
                            gl.enable(glow::BLEND);
                            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                        }
                        gl.uniform_1_f32(res.flat.u["u_bias"].as_ref(), if fr.shading == 0 { 0.0 } else { 0.0004 });
                        res.draw_wire_const(gl, w, col);
                        gl.disable(glow::BLEND);
                    }
                } else if fr.shading != 0 && (it.selected) && !it.editing {
                    // object-mode selection: orange outline-ish wire even if overlay is off
                    if let Some(w) = &m.wire {
                        gl.uniform_1_f32(res.flat.u["u_bias"].as_ref(), 0.0004);
                        res.draw_wire_const(gl, w, if it.active { [1.0, 0.72, 0.3, 1.0] } else { [1.0, 0.55, 0.1, 1.0] });
                    }
                }
                if it.editing {
                    gl.uniform_1_f32(res.flat.u["u_bias"].as_ref(), 0.0006);
                    if fr.xray {
                        gl.disable(glow::DEPTH_TEST);
                    }
                    gl.enable(glow::BLEND);
                    gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                    gl.depth_mask(false);
                    if let Some(b) = &m.ov_tri {
                        res.draw_flat_col(gl, b, glow::TRIANGLES);
                    }
                    gl.depth_mask(true);
                    gl.disable(glow::BLEND);
                    if let Some(b) = &m.ov_line {
                        res.draw_flat_col(gl, b, glow::LINES);
                    }
                    if let Some(b) = &m.ov_pt {
                        res.draw_flat_col(gl, b, glow::POINTS);
                    }
                    gl.enable(glow::DEPTH_TEST);
                }
            }
            // leave state clean for egui
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(true);
            gl.use_program(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            if res.vao.is_some() {
                gl.bind_vertex_array(None);
            }
        }
    }
}
