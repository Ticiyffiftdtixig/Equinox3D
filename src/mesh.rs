//! Polygon mesh (n-gons), selection and render-buffer builders.
use glam::{Vec2, Vec3};
use std::collections::{HashMap, HashSet};


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureMapping { Box, PlanarXY, PlanarXZ, PlanarYZ, Spherical, Cylindrical, Front, Top, Side, Triplanar }
impl TextureMapping {
    pub const ALL: [TextureMapping; 10] = [Self::Box, Self::PlanarXY, Self::PlanarXZ, Self::PlanarYZ, Self::Spherical, Self::Cylindrical, Self::Front, Self::Top, Self::Side, Self::Triplanar];
    pub fn name(self) -> &'static str { match self {
        Self::Box => "Box", Self::PlanarXY => "Planar XY", Self::PlanarXZ => "Planar XZ", Self::PlanarYZ => "Planar YZ",
        Self::Spherical => "Spherical", Self::Cylindrical => "Cylindrical", Self::Front => "Front", Self::Top => "Top",
        Self::Side => "Side", Self::Triplanar => "Triplanar (preview)",
    } }
}

pub type Edge = (u32, u32);
#[inline]
pub fn ekey(a: u32, b: u32) -> Edge {
    if a < b { (a, b) } else { (b, a) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelMode {
    Vert,
    Edge,
    Face,
}

#[derive(Clone, Default)]
pub struct Mesh {
    pub verts: Vec<Vec3>,
    pub faces: Vec<Vec<u32>>,
}

/// Selection state. Which of the three arrays is the "truth" depends on SelMode; `flush` syncs the others.
#[derive(Clone, Default)]
pub struct Selection {
    pub v: Vec<bool>,
    pub e: HashSet<Edge>,
    pub f: Vec<bool>,
}

impl Selection {
    pub fn new(m: &Mesh) -> Self {
        Selection { v: vec![false; m.verts.len()], e: HashSet::new(), f: vec![false; m.faces.len()] }
    }
    pub fn clear(&mut self) {
        self.v.iter_mut().for_each(|x| *x = false);
        self.f.iter_mut().for_each(|x| *x = false);
        self.e.clear();
    }
    pub fn any(&self) -> bool {
        self.v.iter().any(|&x| x)
    }
    pub fn verts(&self) -> Vec<u32> {
        self.v.iter().enumerate().filter(|(_, &s)| s).map(|(i, _)| i as u32).collect()
    }
    pub fn select_all(&mut self, m: &Mesh, mode: SelMode) {
        self.v.iter_mut().for_each(|x| *x = true);
        self.f.iter_mut().for_each(|x| *x = true);
        self.e = m.edges().into_iter().collect();
        self.flush(m, mode);
    }
    pub fn invert(&mut self, m: &Mesh, mode: SelMode) {
        match mode {
            SelMode::Vert => self.v.iter_mut().for_each(|x| *x = !*x),
            SelMode::Face => self.f.iter_mut().for_each(|x| *x = !*x),
            SelMode::Edge => {
                let all = m.edges();
                let old = std::mem::take(&mut self.e);
                self.e = all.into_iter().filter(|e| !old.contains(e)).collect();
            }
        }
        self.flush(m, mode);
    }
    pub fn flush(&mut self, m: &Mesh, mode: SelMode) {
        self.v.resize(m.verts.len(), false);
        self.f.resize(m.faces.len(), false);
        match mode {
            SelMode::Vert => {
                self.e.clear();
                for e in m.edges() {
                    if self.v[e.0 as usize] && self.v[e.1 as usize] {
                        self.e.insert(e);
                    }
                }
                for (i, f) in m.faces.iter().enumerate() {
                    self.f[i] = f.iter().all(|&x| self.v[x as usize]);
                }
            }
            SelMode::Edge => {
                self.v.iter_mut().for_each(|x| *x = false);
                for e in &self.e {
                    self.v[e.0 as usize] = true;
                    self.v[e.1 as usize] = true;
                }
                for (i, f) in m.faces.iter().enumerate() {
                    let k = f.len();
                    self.f[i] = (0..k).all(|j| self.e.contains(&ekey(f[j], f[(j + 1) % k])));
                }
            }
            SelMode::Face => {
                self.v.iter_mut().for_each(|x| *x = false);
                self.e.clear();
                for (i, f) in m.faces.iter().enumerate() {
                    if self.f[i] {
                        let k = f.len();
                        for j in 0..k {
                            self.v[f[j] as usize] = true;
                            self.e.insert(ekey(f[j], f[(j + 1) % k]));
                        }
                    }
                }
            }
        }
    }
}

/// Deterministic UV projection shared by the viewport renderer and UV workspace.
pub fn mapped_uv(p: Vec3, normal: Vec3, bounds: (Vec3, Vec3), mapping: TextureMapping) -> Vec2 {
    let (lo, hi) = bounds;
    let size = (hi - lo).max(Vec3::splat(1.0e-5));
    let q = (p - lo) / size;
    let n = normal.abs();
    let box_axes = if n.x >= n.y && n.x >= n.z { (1, 2) } else if n.y >= n.z { (0, 2) } else { (0, 1) };
    let (u, v) = match mapping {
        TextureMapping::Box | TextureMapping::Triplanar => (q[box_axes.0], q[box_axes.1]),
        TextureMapping::PlanarXY => (q.x, q.y),
        TextureMapping::PlanarXZ | TextureMapping::Top => (q.x, q.z),
        TextureMapping::PlanarYZ | TextureMapping::Side => (q.y, q.z),
        TextureMapping::Front => (q.x, q.y),
        TextureMapping::Cylindrical => {
            let centered = q - Vec3::splat(0.5);
            let angle = centered.z.atan2(centered.x) / std::f32::consts::TAU + 0.5;
            (angle, q.y)
        }
        TextureMapping::Spherical => {
            let centered = q * 2.0 - Vec3::ONE;
            let r = centered.length().max(1.0e-6);
            let longitude = centered.z.atan2(centered.x) / std::f32::consts::TAU + 0.5;
            let latitude = (centered.y / r).clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            (longitude, latitude)
        }
    };
    Vec2::new(u, v)
}


impl Mesh {
    pub fn edges(&self) -> Vec<Edge> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for f in &self.faces {
            let n = f.len();
            for i in 0..n {
                let e = ekey(f[i], f[(i + 1) % n]);
                if seen.insert(e) {
                    out.push(e);
                }
            }
        }
        out
    }
    pub fn edge_faces(&self) -> HashMap<Edge, Vec<usize>> {
        let mut m: HashMap<Edge, Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            let n = f.len();
            for i in 0..n {
                m.entry(ekey(f[i], f[(i + 1) % n])).or_default().push(fi);
            }
        }
        m
    }
    pub fn vert_faces(&self) -> Vec<Vec<usize>> {
        let mut r = vec![Vec::new(); self.verts.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            for &v in f {
                r[v as usize].push(fi);
            }
        }
        r
    }
    pub fn neighbors(&self) -> Vec<Vec<u32>> {
        let mut r: Vec<Vec<u32>> = vec![Vec::new(); self.verts.len()];
        for (a, b) in self.edges() {
            r[a as usize].push(b);
            r[b as usize].push(a);
        }
        r
    }
    pub fn face_normal(&self, f: &[u32]) -> Vec3 {
        let mut n = Vec3::ZERO;
        let k = f.len();
        for i in 0..k {
            let a = self.verts[f[i] as usize];
            let b = self.verts[f[(i + 1) % k] as usize];
            n.x += (a.y - b.y) * (a.z + b.z);
            n.y += (a.z - b.z) * (a.x + b.x);
            n.z += (a.x - b.x) * (a.y + b.y);
        }
        n.normalize_or_zero()
    }
    pub fn face_center(&self, f: &[u32]) -> Vec3 {
        let mut c = Vec3::ZERO;
        for &i in f {
            c += self.verts[i as usize];
        }
        c / f.len().max(1) as f32
    }
    pub fn tri_count(&self) -> usize {
        self.faces.iter().map(|f| f.len().saturating_sub(2)).sum()
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.verts {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        if self.verts.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
    }
    /// Remove vertices not used by any face; returns old->new map (u32::MAX = removed).
    pub fn compact_map(&mut self) -> Vec<u32> {
        let mut used = vec![false; self.verts.len()];
        for f in &self.faces {
            for &i in f {
                used[i as usize] = true;
            }
        }
        let mut map = vec![u32::MAX; self.verts.len()];
        let mut nv = Vec::new();
        for (i, u) in used.iter().enumerate() {
            if *u {
                map[i] = nv.len() as u32;
                nv.push(self.verts[i]);
            }
        }
        for f in &mut self.faces {
            for i in f.iter_mut() {
                *i = map[*i as usize];
            }
        }
        self.verts = nv;
        map
    }
    pub fn compact(&mut self) {
        self.compact_map();
    }

    pub fn vertex_normals(&self) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; self.verts.len()];
        for f in &self.faces {
            let fnrm = self.face_normal(f);
            let k = f.len();
            for i in 0..k {
                let p = self.verts[f[i] as usize];
                let a = (self.verts[f[(i + 1) % k] as usize] - p).normalize_or_zero();
                let b = (self.verts[f[(i + k - 1) % k] as usize] - p).normalize_or_zero();
                let ang = a.dot(b).clamp(-1.0, 1.0).acos();
                n[f[i] as usize] += fnrm * ang;
            }
        }
        n.iter().map(|v| v.normalize_or_zero()).collect()
    }

    /// Interleaved pos(3) normal(3) uv(2) triangles, with selectable automatic UV projection.
    pub fn build_solid(&self, smooth: bool) -> Vec<f32> {
        self.build_solid_mapped(smooth, TextureMapping::Box)
    }

    pub fn build_solid_mapped(&self, smooth: bool, mapping: TextureMapping) -> Vec<f32> {
        self.build_solid_mapped_with_offsets(smooth, mapping, &[])
    }

    /// Build the render buffer using automatic projection plus editable per-corner UV offsets.
    /// UV offsets are intentionally stored per face corner so seams remain independently editable.
    pub fn build_solid_mapped_with_offsets(
        &self,
        smooth: bool,
        mapping: TextureMapping,
        offsets: &[Vec<Vec2>],
    ) -> Vec<f32> {
        let vn = if smooth { Some(self.vertex_normals()) } else { None };
        let bounds = self.bounds();
        let mut out = Vec::with_capacity(self.tri_count() * 24);
        for (face_index, f) in self.faces.iter().enumerate() {
            if f.len() < 3 { continue; }
            let n = self.face_normal(f);
            let corner_uv = |corner: usize, vi: u32| {
                let p = self.verts[vi as usize];
                let base = mapped_uv(p, n, bounds, mapping);
                base + offsets.get(face_index).and_then(|face| face.get(corner)).copied().unwrap_or(Vec2::ZERO)
            };
            let push = |out: &mut Vec<f32>, corner: usize, vi: u32| {
                let p = self.verts[vi as usize];
                let nn = match &vn { Some(v) => v[vi as usize], None => n };
                let uv = corner_uv(corner, vi);
                out.extend_from_slice(&[p.x, p.y, p.z, nn.x, nn.y, nn.z, uv.x, uv.y]);
            };
            for i in 1..f.len() - 1 {
                push(&mut out, 0, f[0]);
                push(&mut out, i, f[i]);
                push(&mut out, i + 1, f[i + 1]);
            }
        }
        out
    }

    /// Best-effort smart projection chooser. It chooses a stable automatic projection from
    /// the mesh aspect ratio and radial consistency; it is not a seam-aware unwrap solver.
    pub fn smart_uv_mapping(&self) -> TextureMapping {
        if self.verts.is_empty() { return TextureMapping::Box; }
        let (lo, hi) = self.bounds();
        let size = (hi - lo).abs().max(Vec3::splat(1.0e-5));
        let max_axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
        let min_axis = if size.x <= size.y && size.x <= size.z { 0 } else if size.y <= size.z { 1 } else { 2 };
        let smallest = size[min_axis];
        let largest = size[max_axis].max(1.0e-5);
        if smallest / largest < 0.12 {
            return match min_axis {
                0 => TextureMapping::PlanarYZ,
                1 => TextureMapping::PlanarXZ,
                _ => TextureMapping::PlanarXY,
            };
        }
        let center = (lo + hi) * 0.5;
        let radii: Vec<f32> = self.verts.iter().map(|v| (*v - center).length()).collect();
        let mean = radii.iter().sum::<f32>() / radii.len().max(1) as f32;
        let variance = radii.iter().map(|r| (r - mean).powi(2)).sum::<f32>() / radii.len().max(1) as f32;
        let cv = variance.sqrt() / mean.max(1.0e-5);
        if cv < 0.12 && (size.x / size.y.max(1.0e-5) - 1.0).abs() < 0.25 && (size.z / size.y.max(1.0e-5) - 1.0).abs() < 0.25 {
            return TextureMapping::Spherical;
        }
        let radial_ratio = (size.x / size.z.max(1.0e-5)).max(size.z / size.x.max(1.0e-5));
        if max_axis == 1 && radial_ratio < 1.25 {
            return TextureMapping::Cylindrical;
        }
        TextureMapping::Box
    }

    pub fn face_uvs(&self, face_index: usize, mapping: TextureMapping) -> Vec<Vec2> {
        self.face_uvs_with_offsets(face_index, mapping, &[])
    }

    pub fn face_uvs_with_offsets(&self, face_index: usize, mapping: TextureMapping, offsets: &[Vec<Vec2>]) -> Vec<Vec2> {
        let Some(face) = self.faces.get(face_index) else { return Vec::new(); };
        let normal = self.face_normal(face);
        let bounds = self.bounds();
        face.iter().enumerate().map(|(corner, &i)| {
            mapped_uv(self.verts[i as usize], normal, bounds, mapping)
                + offsets.get(face_index).and_then(|values| values.get(corner)).copied().unwrap_or(Vec2::ZERO)
        }).collect()
    }
    pub fn build_wire(&self) -> Vec<f32> {
        let mut out = Vec::new();
        for (a, b) in self.edges() {
            let (p, q) = (self.verts[a as usize], self.verts[b as usize]);
            out.extend_from_slice(&[p.x, p.y, p.z, q.x, q.y, q.z]);
        }
        out
    }



    // ---------------- primitives ----------------
    pub fn plane() -> Mesh {
        Mesh {
            verts: vec![Vec3::new(-1., -1., 0.), Vec3::new(1., -1., 0.), Vec3::new(1., 1., 0.), Vec3::new(-1., 1., 0.)],
            faces: vec![vec![0, 1, 2, 3]],
        }
    }
    pub fn cube() -> Mesh {
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        Mesh {
            verts: vec![
                v(-1., -1., -1.), v(1., -1., -1.), v(1., 1., -1.), v(-1., 1., -1.),
                v(-1., -1., 1.), v(1., -1., 1.), v(1., 1., 1.), v(-1., 1., 1.),
            ],
            faces: vec![
                vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 4],
                vec![3, 7, 6, 2], vec![0, 4, 7, 3], vec![1, 2, 6, 5],
            ],
        }
    }
    pub fn cylinder(n: usize) -> Mesh {
        let mut m = Mesh::default();
        for z in [-1.0f32, 1.0] {
            for i in 0..n {
                let t = i as f32 / n as f32 * std::f32::consts::TAU;
                m.verts.push(Vec3::new(t.cos(), t.sin(), z));
            }
        }
        for i in 0..n {
            let j = (i + 1) % n;
            m.faces.push(vec![i as u32, j as u32, (n + j) as u32, (n + i) as u32]);
        }
        m.faces.push((n..2 * n).map(|i| i as u32).collect());
        m.faces.push((0..n).rev().map(|i| i as u32).collect());
        m
    }
    pub fn cone(n: usize) -> Mesh {
        let mut m = Mesh::default();
        for i in 0..n {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            m.verts.push(Vec3::new(t.cos(), t.sin(), -1.0));
        }
        m.verts.push(Vec3::new(0., 0., 1.));
        for i in 0..n {
            m.faces.push(vec![i as u32, ((i + 1) % n) as u32, n as u32]);
        }
        m.faces.push((0..n).rev().map(|i| i as u32).collect());
        m
    }
    pub fn uv_sphere(seg: usize, rings: usize) -> Mesh {
        let mut m = Mesh::default();
        m.verts.push(Vec3::new(0., 0., 1.));
        for r in 1..rings {
            let th = std::f32::consts::PI * r as f32 / rings as f32;
            for i in 0..seg {
                let ph = std::f32::consts::TAU * i as f32 / seg as f32;
                m.verts.push(Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()));
            }
        }
        m.verts.push(Vec3::new(0., 0., -1.));
        let idx = |r: usize, i: usize| (1 + (r - 1) * seg + i % seg) as u32;
        for i in 0..seg {
            m.faces.push(vec![0, idx(1, i), idx(1, i + 1)]);
        }
        for r in 1..rings - 1 {
            for i in 0..seg {
                m.faces.push(vec![idx(r, i), idx(r + 1, i), idx(r + 1, i + 1), idx(r, i + 1)]);
            }
        }
        let bottom = (m.verts.len() - 1) as u32;
        for i in 0..seg {
            m.faces.push(vec![bottom, idx(rings - 1, i + 1), idx(rings - 1, i)]);
        }
        m
    }
    pub fn torus(major: usize, minor: usize) -> Mesh {
        let mut m = Mesh::default();
        let (r1, r2) = (1.0f32, 0.35f32);
        for i in 0..major {
            let u = std::f32::consts::TAU * i as f32 / major as f32;
            for j in 0..minor {
                let v = std::f32::consts::TAU * j as f32 / minor as f32;
                let rr = r1 + r2 * v.cos();
                m.verts.push(Vec3::new(rr * u.cos(), rr * u.sin(), r2 * v.sin()));
            }
        }
        let id = |i: usize, j: usize| ((i % major) * minor + j % minor) as u32;
        for i in 0..major {
            for j in 0..minor {
                m.faces.push(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        m
    }
}
