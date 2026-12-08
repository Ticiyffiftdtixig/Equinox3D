//! Model interchange helpers for STL, PLY, and glTF 2.0.
//! Equinox uses Z-up internally; exported engine formats use Y-up (x, z, -y).
use crate::mesh::{mapped_uv, Mesh, TextureMapping};
use crate::modifiers::evaluate;
use crate::Object;
use glam::{Mat3, Vec3};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const CHECKER_PNG: &[u8] = include_bytes!("../assets/equinox_checker.png");

fn to_engine(p: Vec3) -> Vec3 { Vec3::new(p.x, p.z, -p.y) }
fn from_engine(p: Vec3) -> Vec3 { Vec3::new(p.x, -p.z, p.y) }

fn push_vertex(mesh: &mut Mesh, map: &mut HashMap<[u32; 3], u32>, p: Vec3) -> u32 {
    let key = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    if let Some(&i) = map.get(&key) { return i; }
    let i = mesh.verts.len() as u32;
    mesh.verts.push(p);
    map.insert(key, i);
    i
}

pub fn import_stl(path: &str) -> Result<Mesh, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut mesh = Mesh::default();
    let mut map = HashMap::new();
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        if 84usize.checked_add(count.saturating_mul(50)) == Some(bytes.len()) {
            for t in 0..count {
                let base = 84 + t * 50 + 12;
                let mut face = Vec::with_capacity(3);
                for j in 0..3 {
                    let off = base + j * 12;
                    let x = f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
                    let y = f32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
                    let z = f32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
                    face.push(push_vertex(&mut mesh, &mut map, from_engine(Vec3::new(x, y, z))));
                }
                mesh.faces.push(face);
            }
            if !mesh.faces.is_empty() { return Ok(mesh); }
        }
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "STL is neither a valid binary STL nor UTF-8 ASCII STL".to_string())?;
    let mut tri = Vec::with_capacity(3);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next().map(|s| s.eq_ignore_ascii_case("vertex")).unwrap_or(false) {
            let nums: Vec<f32> = words.take(3).filter_map(|s| s.parse::<f32>().ok()).collect();
            if nums.len() == 3 {
                tri.push(push_vertex(&mut mesh, &mut map, from_engine(Vec3::new(nums[0], nums[1], nums[2]))));
                if tri.len() == 3 {
                    mesh.faces.push(std::mem::take(&mut tri));
                }
            }
        }
    }
    if mesh.faces.is_empty() { Err("No triangles found in STL file".into()) } else { Ok(mesh) }
}

pub fn export_stl(objects: &[Object], path: &str) -> Result<(), String> {
    let mut triangles: Vec<[Vec3; 3]> = Vec::new();
    for o in objects.iter().filter(|o| o.visible) {
        let m = evaluate(&o.mesh, &o.mods, 8);
        let matrix = o.matrix();
        for f in &m.faces {
            if f.len() < 3 { continue; }
            for i in 1..f.len() - 1 {
                triangles.push([
                    to_engine(matrix.transform_point3(m.verts[f[0] as usize])),
                    to_engine(matrix.transform_point3(m.verts[f[i] as usize])),
                    to_engine(matrix.transform_point3(m.verts[f[i + 1] as usize])),
                ]);
            }
        }
    }
    if triangles.is_empty() { return Err("There is no visible mesh geometry to export".into()); }
    if triangles.len() > u32::MAX as usize { return Err("STL export exceeds the binary triangle limit".into()); }
    let mut out = vec![0u8; 80];
    let header = b"Equinox binary STL - Y up";
    out[..header.len()].copy_from_slice(header);
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for tri in triangles {
        let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
        for v in [n, tri[0], tri[1], tri[2]] {
            for c in [v.x, v.y, v.z] { out.extend_from_slice(&c.to_le_bytes()); }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    fs::write(path, out).map_err(|e| e.to_string())
}

pub fn import_ply(path: &str) -> Result<Mesh, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (header, body) = text.split_once("end_header").ok_or("PLY header has no end_header")?;
    if !header.lines().any(|l| l.trim() == "format ascii 1.0") {
        return Err("Only ASCII PLY 1.0 is supported for import".into());
    }
    let mut vertex_count = None;
    let mut face_count = None;
    for line in header.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() == 3 && p[0] == "element" && p[1] == "vertex" { vertex_count = p[2].parse::<usize>().ok(); }
        if p.len() == 3 && p[0] == "element" && p[1] == "face" { face_count = p[2].parse::<usize>().ok(); }
    }
    let vertex_count = vertex_count.ok_or("PLY vertex element is missing")?;
    let face_count = face_count.unwrap_or(0);
    let lines: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < vertex_count + face_count { return Err("PLY body is truncated".into()); }
    let mut mesh = Mesh::default();
    for line in lines.iter().take(vertex_count) {
        let c: Vec<f32> = line.split_whitespace().take(3).filter_map(|v| v.parse().ok()).collect();
        if c.len() != 3 { return Err("Invalid PLY vertex record".into()); }
        mesh.verts.push(from_engine(Vec3::new(c[0], c[1], c[2])));
    }
    for line in lines.iter().skip(vertex_count).take(face_count) {
        let nums: Vec<usize> = line.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        if nums.is_empty() || nums[0] < 3 || nums.len() < nums[0] + 1 { continue; }
        let face: Vec<u32> = nums[1..=nums[0]].iter().map(|&i| i as u32).collect();
        if face.iter().all(|&i| (i as usize) < mesh.verts.len()) { mesh.faces.push(face); }
    }
    if mesh.faces.is_empty() { Err("No valid faces found in PLY file".into()) } else { Ok(mesh) }
}

pub fn export_ply(objects: &[Object], path: &str) -> Result<(), String> {
    use std::fmt::Write as FmtWrite;
    let mut vertices = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    for o in objects.iter().filter(|o| o.visible) {
        let m = evaluate(&o.mesh, &o.mods, 8);
        let matrix = o.matrix();
        let base = vertices.len();
        vertices.extend(m.verts.iter().map(|v| to_engine(matrix.transform_point3(*v))));
        for f in &m.faces { if f.len() >= 3 { faces.push(f.iter().map(|&i| base + i as usize).collect()); } }
    }
    if faces.is_empty() { return Err("There is no visible mesh geometry to export".into()); }
    let mut out = String::from("ply\nformat ascii 1.0\ncomment Exported by Equinox\n");
    writeln!(out, "element vertex {}\nproperty float x\nproperty float y\nproperty float z", vertices.len()).map_err(|e| e.to_string())?;
    writeln!(out, "element face {}\nproperty list uchar uint vertex_indices\nend_header", faces.len()).map_err(|e| e.to_string())?;
    for v in vertices { writeln!(out, "{} {} {}", v.x, v.y, v.z).map_err(|e| e.to_string())?; }
    for f in faces { write!(out, "{}", f.len()).map_err(|e| e.to_string())?; for i in f { write!(out, " {i}").map_err(|e| e.to_string())?; } out.push('\n'); }
    fs::write(path, out).map_err(|e| e.to_string())
}

fn align4(bytes: &mut Vec<u8>) { while bytes.len() % 4 != 0 { bytes.push(0); } }
fn add_f32_accessor(
    bin: &mut Vec<u8>, views: &mut Vec<Value>, accessors: &mut Vec<Value>, data: &[f32], count: usize, kind: &str,
    bounds: Option<(Vec<f32>, Vec<f32>)>,
) -> usize {
    align4(bin);
    let offset = bin.len();
    for v in data { bin.extend_from_slice(&v.to_le_bytes()); }
    let view = views.len();
    views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bin.len()-offset,"target":34962}));
    let accessor = accessors.len();
    let mut a = json!({"bufferView":view,"componentType":5126,"count":count,"type":kind});
    if let Some((min, max)) = bounds { a["min"] = json!(min); a["max"] = json!(max); }
    accessors.push(a);
    accessor
}
fn add_index_accessor(bin: &mut Vec<u8>, views: &mut Vec<Value>, accessors: &mut Vec<Value>, data: &[u32]) -> usize {
    align4(bin);
    let offset = bin.len();
    for v in data { bin.extend_from_slice(&v.to_le_bytes()); }
    let view = views.len();
    views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bin.len()-offset,"target":34963}));
    let accessor = accessors.len();
    accessors.push(json!({"bufferView":view,"componentType":5125,"count":data.len(),"type":"SCALAR","min":[0],"max":[data.len().saturating_sub(1)]}));
    accessor
}

pub fn export_gltf(objects: &[Object], path: &str, mapping: TextureMapping, texture_path: &str) -> Result<(), String> {
    let mut bin = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut materials = Vec::new();
    for o in objects.iter().filter(|o| o.visible) {
        let m = evaluate(&o.mesh, &o.mods, 8);
        if m.faces.is_empty() { continue; }
        let matrix = o.matrix();
        let normal_matrix = Mat3::from_mat4(matrix).inverse().transpose();
        let smooth_normals = if o.smooth { Some(m.vertex_normals()) } else { None };
        let uv_bounds = m.bounds();
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for (face_index, f) in m.faces.iter().enumerate() {
            if f.len() < 3 { continue; }
            let face_n = m.face_normal(f);
            for tri in 1..f.len()-1 {
                for (corner, vi) in [(0, f[0]), (tri, f[tri]), (tri + 1, f[tri + 1])] {
                    let local = m.verts[vi as usize];
                    let p = to_engine(matrix.transform_point3(local));
                    min = min.min(p); max = max.max(p);
                    positions.extend_from_slice(&[p.x,p.y,p.z]);
                    let n = smooth_normals.as_ref().map(|ns| ns[vi as usize]).unwrap_or(face_n);
                    let n = to_engine(normal_matrix * n).normalize_or_zero();
                    normals.extend_from_slice(&[n.x,n.y,n.z]);
                    let uv_offset = if m.faces.as_slice() == o.mesh.faces.as_slice() {
                        o.uv_offsets.get(face_index).and_then(|face| face.get(corner)).copied().unwrap_or(glam::Vec2::ZERO)
                    } else { glam::Vec2::ZERO };
                    let uv = mapped_uv(local, face_n, uv_bounds, mapping) + uv_offset;
                    uvs.extend_from_slice(&[uv.x, uv.y]);
                }
            }
        }
        if positions.is_empty() { continue; }
        let count = positions.len()/3;
        let index_data: Vec<u32> = (0..count as u32).collect();
        let pos_acc = add_f32_accessor(&mut bin,&mut views,&mut accessors,&positions,count,"VEC3",Some((vec![min.x,min.y,min.z],vec![max.x,max.y,max.z])));
        let nor_acc = add_f32_accessor(&mut bin,&mut views,&mut accessors,&normals,count,"VEC3",None);
        let uv_acc = add_f32_accessor(&mut bin,&mut views,&mut accessors,&uvs,count,"VEC2",None);
        let idx_acc = add_index_accessor(&mut bin,&mut views,&mut accessors,&index_data);
        let mat_index = materials.len();
        materials.push(json!({
            "name":format!("{}_Material",o.name),
            "pbrMetallicRoughness":{
                "baseColorFactor":[o.color[0],o.color[1],o.color[2],1.0],
                "baseColorTexture":{"index":0},
                "metallicFactor":0.0,
                "roughnessFactor":0.72
            },
            "doubleSided":true
        }));
        let mesh_index = meshes.len();
        meshes.push(json!({"name":o.name,"primitives":[{"attributes":{"POSITION":pos_acc,"NORMAL":nor_acc,"TEXCOORD_0":uv_acc},"indices":idx_acc,"material":mat_index,"mode":4}]}));
        nodes.push(json!({"name":o.name,"mesh":mesh_index}));
    }
    if meshes.is_empty() { return Err("There is no visible mesh geometry to export".into()); }
    let path_obj = Path::new(path);
    let stem = path_obj.file_stem().and_then(|s|s.to_str()).unwrap_or("equinox_model");
    let parent = path_obj.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let bin_name = format!("{stem}.bin");
    let tex_name = format!("{stem}_basecolor.png");
    let gltf = json!({
        "asset":{"version":"2.0","generator":"Equinox 3D Editor"},
        "scene":0,
        "scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],
        "nodes":nodes,
        "meshes":meshes,
        "materials":materials,
        "textures":[{"sampler":0,"source":0}],
        "images":[{"uri":tex_name}],
        "samplers":[{"magFilter":9729,"minFilter":9987,"wrapS":10497,"wrapT":10497}],
        "buffers":[{"uri":bin_name,"byteLength":bin.len()}],
        "bufferViews":views,
        "accessors":accessors
    });
    let json_bytes = serde_json::to_vec_pretty(&gltf).map_err(|e| e.to_string())?;
    fs::write(parent.join(&bin_name), bin).map_err(|e| e.to_string())?;
    let texture_png = if !texture_path.is_empty() && Path::new(texture_path).exists() {
        let dynamic = image::open(texture_path).map_err(|e| format!("Could not reopen texture for export: {e}"))?;
        let mut bytes = std::io::Cursor::new(Vec::new());
        dynamic.write_to(&mut bytes, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        bytes.into_inner()
    } else { CHECKER_PNG.to_vec() };
    fs::write(parent.join(&tex_name), texture_png).map_err(|e| e.to_string())?;
    fs::write(path, json_bytes).map_err(|e| e.to_string())
}

/// Import mesh geometry from glTF 2.0 JSON or GLB. The first scene's mesh primitives are
/// merged into one Equinox mesh. Triangle positions and 8/16/32-bit indices are supported;
/// skins, animation, morph targets and compressed extensions are intentionally ignored.
pub fn import_gltf(path: &str) -> Result<Mesh, String> {
    let path_obj = Path::new(path);
    let file = fs::read(path).map_err(|e| format!("Could not read glTF file: {e}"))?;
    let (json_bytes, glb_bin) = if file.len() >= 12 && &file[0..4] == b"glTF" {
        let version = u32::from_le_bytes(file[4..8].try_into().unwrap());
        let declared = u32::from_le_bytes(file[8..12].try_into().unwrap()) as usize;
        if version != 2 || declared > file.len() { return Err("Unsupported or truncated GLB container".into()); }
        let mut at = 12usize;
        let mut json_chunk = None;
        let mut bin_chunk = None;
        while at + 8 <= declared {
            let len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            let kind = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap());
            at += 8;
            if at.checked_add(len).map_or(true, |end| end > declared) { return Err("Invalid GLB chunk length".into()); }
            if kind == 0x4E4F534A { json_chunk = Some(file[at..at + len].to_vec()); }
            if kind == 0x004E4942 { bin_chunk = Some(file[at..at + len].to_vec()); }
            at += len;
        }
        (json_chunk.ok_or("GLB has no JSON chunk")?, bin_chunk)
    } else {
        (file, None)
    };
    let document: Value = serde_json::from_slice(&json_bytes).map_err(|e| format!("Invalid glTF JSON: {e}"))?;
    if document.pointer("/asset/version").and_then(Value::as_str) != Some("2.0") {
        return Err("Only glTF 2.0 is supported".into());
    }
    let parent = path_obj.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let buffers_json = document.get("buffers").and_then(Value::as_array).ok_or("glTF has no buffers")?;
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    for (index, buffer) in buffers_json.iter().enumerate() {
        let data = if let Some(uri) = buffer.get("uri").and_then(Value::as_str) {
            if uri.starts_with("data:") { return Err("Data-URI embedded glTF buffers are not supported yet; use GLB or external .bin buffers".into()); }
            fs::read(parent.join(uri)).map_err(|e| format!("Could not read buffer '{uri}': {e}"))?
        } else if index == 0 {
            glb_bin.clone().ok_or("GLB buffer is missing its BIN chunk")?
        } else {
            return Err("A glTF buffer has no URI or matching GLB BIN chunk".into());
        };
        let expected = buffer.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
        if data.len() < expected { return Err(format!("Buffer {index} is shorter than byteLength")); }
        buffers.push(data);
    }
    let views = document.get("bufferViews").and_then(Value::as_array).ok_or("glTF has no bufferViews")?;
    let accessors = document.get("accessors").and_then(Value::as_array).ok_or("glTF has no accessors")?;
    let read_accessor_bytes = |accessor_index: usize, element_size: usize| -> Result<(Vec<u8>, usize, usize), String> {
        let accessor = accessors.get(accessor_index).ok_or("Accessor index is out of range")?;
        if accessor.get("sparse").is_some() { return Err("Sparse glTF accessors are not supported yet".into()); }
        let view_index = accessor.get("bufferView").and_then(Value::as_u64).ok_or("Accessor has no bufferView")? as usize;
        let view = views.get(view_index).ok_or("bufferView index is out of range")?;
        let buffer_index = view.get("buffer").and_then(Value::as_u64).unwrap_or(0) as usize;
        let buffer = buffers.get(buffer_index).ok_or("buffer index is out of range")?;
        let view_offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let accessor_offset = accessor.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let count = accessor.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let stride = view.get("byteStride").and_then(Value::as_u64).unwrap_or(element_size as u64) as usize;
        if stride < element_size { return Err("bufferView byteStride is too small".into()); }
        let start = view_offset.checked_add(accessor_offset).ok_or("Accessor byte offset overflow")?;
        let end = if count == 0 { start } else { start.checked_add((count - 1).saturating_mul(stride)).and_then(|v| v.checked_add(element_size)).ok_or("Accessor range overflow")? };
        if end > buffer.len() { return Err("Accessor points outside its buffer".into()); }
        Ok((buffer[start..end].to_vec(), stride, count))
    };
    let mut result = Mesh::default();
    let meshes = document.get("meshes").and_then(Value::as_array).ok_or("glTF has no meshes")?;
    for mesh_def in meshes {
        let primitives = mesh_def.get("primitives").and_then(Value::as_array).ok_or("Mesh has no primitives")?;
        for primitive in primitives {
            if primitive.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 { continue; }
            let position_index = primitive.pointer("/attributes/POSITION").and_then(Value::as_u64).ok_or("Primitive has no POSITION attribute")? as usize;
            let pos_accessor = accessors.get(position_index).ok_or("POSITION accessor is out of range")?;
            if pos_accessor.get("componentType").and_then(Value::as_u64) != Some(5126) || pos_accessor.get("type").and_then(Value::as_str) != Some("VEC3") {
                return Err("POSITION must be a float VEC3 accessor".into());
            }
            let (pos_bytes, pos_stride, pos_count) = read_accessor_bytes(position_index, 12)?;
            let base = result.verts.len() as u32;
            for n in 0..pos_count {
                let offset = n * pos_stride;
                let x = f32::from_le_bytes(pos_bytes[offset..offset + 4].try_into().unwrap());
                let y = f32::from_le_bytes(pos_bytes[offset + 4..offset + 8].try_into().unwrap());
                let z = f32::from_le_bytes(pos_bytes[offset + 8..offset + 12].try_into().unwrap());
                result.verts.push(from_engine(Vec3::new(x, y, z)));
            }
            let indices: Vec<u32> = if let Some(index) = primitive.get("indices").and_then(Value::as_u64) {
                let ai = index as usize;
                let accessor = accessors.get(ai).ok_or("Indices accessor is out of range")?;
                if accessor.get("type").and_then(Value::as_str) != Some("SCALAR") { return Err("Indices accessor must be SCALAR".into()); }
                let component = accessor.get("componentType").and_then(Value::as_u64).ok_or("Indices accessor has no componentType")?;
                let width = match component { 5121 => 1, 5123 => 2, 5125 => 4, _ => return Err("Indices must use unsigned byte, short or int".into()) };
                let (bytes, stride, count) = read_accessor_bytes(ai, width)?;
                (0..count).map(|n| {
                    let o = n * stride;
                    match width {
                        1 => bytes[o] as u32,
                        2 => u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap()) as u32,
                        _ => u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()),
                    }
                }).collect()
            } else { (0..pos_count as u32).collect() };
            if indices.len() % 3 != 0 { return Err("Triangle index count is not divisible by three".into()); }
            for tri in indices.chunks_exact(3) {
                if tri.iter().any(|&v| v as usize >= pos_count) { return Err("Primitive index exceeds POSITION count".into()); }
                result.faces.push(vec![base + tri[0], base + tri[1], base + tri[2]]);
            }
        }
    }
    if result.faces.is_empty() { return Err("No supported triangle primitives found in glTF".into()); }
    Ok(result)
}

/// Export a self-contained glTF 2.0 binary (GLB) by embedding geometry buffers and the base-color PNG.
pub fn export_glb(objects: &[Object], path: &str, mapping: TextureMapping, texture_path: &str) -> Result<(), String> {
    let output = Path::new(path);
    let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("equinox_model");
    let temp_gltf = parent.join(format!("{stem}.__equinox_glb_tmp.gltf"));
    export_gltf(objects, temp_gltf.to_str().ok_or("Invalid output path")?, mapping, texture_path)?;
    let result = (|| -> Result<(), String> {
        let mut json_doc: Value = serde_json::from_slice(&fs::read(&temp_gltf).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let bin_path = temp_gltf.with_extension("bin");
        let tex_path = parent.join(format!("{stem}.__equinox_glb_tmp_basecolor.png"));
        let mut bin = fs::read(&bin_path).map_err(|e| e.to_string())?;
        let png = fs::read(&tex_path).map_err(|e| e.to_string())?;
        while bin.len() % 4 != 0 { bin.push(0); }
        let image_offset = bin.len();
        bin.extend_from_slice(&png);
        let image_len = png.len();
        let buffers = json_doc.get_mut("buffers").and_then(Value::as_array_mut).ok_or("Generated glTF has no buffers")?;
        if let Some(buffer) = buffers.get_mut(0) {
            if let Some(map) = buffer.as_object_mut() {
                map.remove("uri");
                map.insert("byteLength".into(), json!(bin.len()));
            }
        }
        let views = json_doc.get_mut("bufferViews").and_then(Value::as_array_mut).ok_or("Generated glTF has no bufferViews")?;
        let image_view = views.len();
        views.push(json!({"buffer":0,"byteOffset":image_offset,"byteLength":image_len}));
        let images = json_doc.get_mut("images").and_then(Value::as_array_mut).ok_or("Generated glTF has no images")?;
        if let Some(image) = images.get_mut(0) {
            if let Some(map) = image.as_object_mut() {
                map.remove("uri");
                map.insert("mimeType".into(), json!("image/png"));
                map.insert("bufferView".into(), json!(image_view));
            }
        }
        let mut json_bytes = serde_json::to_vec(&json_doc).map_err(|e| e.to_string())?;
        while json_bytes.len() % 4 != 0 { json_bytes.push(b' '); }
        while bin.len() % 4 != 0 { bin.push(0); }
        let total_len = 12usize + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);
        fs::write(path, glb).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(&temp_gltf);
    let _ = fs::remove_file(temp_gltf.with_extension("bin"));
    let _ = fs::remove_file(parent.join(format!("{stem}.__equinox_glb_tmp_basecolor.png")));
    result
}
