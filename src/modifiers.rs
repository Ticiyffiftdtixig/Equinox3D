//! Non-destructive modifier stack: Mirror, Subdivision Surface, Decimate, Smooth, Bevel.
use crate::mesh::*;
use glam::Vec3;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub enum ModKind {
    Mirror { axes: [bool; 3], merge: f32 },
    Subsurf { levels: u8 },
    Decimate { ratio: f32 },
    Smooth { iterations: u32, factor: f32 },
    Bevel { width: f32 },
    FillHoles,
}

#[derive(Clone, Debug)]
pub struct Modifier {
    pub kind: ModKind,
    pub enabled: bool,
}

impl ModKind {
    pub fn name(&self) -> &'static str {
        match self {
            ModKind::Mirror { .. } => "Mirror",
            ModKind::Subsurf { .. } => "Subdivision Surface",
            ModKind::Decimate { .. } => "Decimate",
            ModKind::Smooth { .. } => "Smooth",
            ModKind::Bevel { .. } => "Bevel",
            ModKind::FillHoles => "Auto Fill Holes",
        }
    }
    pub fn defaults() -> Vec<ModKind> {
        vec![
            ModKind::Mirror { axes: [true, false, false], merge: 0.001 },
            ModKind::Subsurf { levels: 1 },
            ModKind::Decimate { ratio: 0.5 },
            ModKind::Smooth { iterations: 5, factor: 0.5 },
            ModKind::Bevel { width: 0.1 },
        ]
    }
}

/// `subsurf_cap` limits subdivision levels in the viewport (performance).
pub fn evaluate(base: &Mesh, mods: &[Modifier], subsurf_cap: u8) -> Mesh {
    let mut m = base.clone();
    for md in mods.iter().filter(|m| m.enabled) {
        m = apply(&m, &md.kind, subsurf_cap);
    }
    m
}

pub fn apply(m: &Mesh, k: &ModKind, subsurf_cap: u8) -> Mesh {
    match k {
        ModKind::Mirror { axes, merge } => {
            let mut r = m.clone();
            for a in 0..3 {
                if axes[a] {
                    r = mirror(&r, a, *merge);
                }
            }
            r
        }
        ModKind::Subsurf { levels } => {
            let mut r = m.clone();
            for _ in 0..(*levels).min(subsurf_cap) {
                if r.faces.len() > 150_000 {
                    break;
                }
                r = subsurf(&r);
            }
            r
        }
        ModKind::Decimate { ratio } => decimate(m, *ratio),
        ModKind::Smooth { iterations, factor } => smooth(m, *iterations, *factor),
        ModKind::Bevel { width } => bevel(m, *width),
        ModKind::FillHoles => fill_holes(m),
    }
}

fn mirror(m: &Mesh, axis: usize, thr: f32) -> Mesh {
    let mut out = m.clone();
    let mut map = Vec::with_capacity(m.verts.len());
    for (i, v) in m.verts.iter().enumerate() {
        if v[axis].abs() <= thr {
            out.verts[i][axis] = 0.0;
            map.push(i as u32);
        } else {
            let mut p = *v;
            p[axis] = -p[axis];
            map.push(out.verts.len() as u32);
            out.verts.push(p);
        }
    }
    for f in &m.faces {
        if f.iter().all(|&i| map[i as usize] == i) {
            continue;
        }
        out.faces.push(f.iter().rev().map(|&i| map[i as usize]).collect());
    }
    out
}

/// Catmull-Clark subdivision (n-gon input, quad output).
pub fn subsurf(m: &Mesh) -> Mesh {
    let nv = m.verts.len();
    let nf = m.faces.len();
    let fp: Vec<Vec3> = m.faces.iter().map(|f| m.face_center(f)).collect();
    let ef = m.edge_faces();
    let mut eidx: HashMap<Edge, u32> = HashMap::new();
    let mut verts = m.verts.clone();
    verts.extend(fp.iter().copied());
    let mut epos: HashMap<Edge, Vec3> = HashMap::new();
    for (&e, fs) in &ef {
        let (a, b) = (m.verts[e.0 as usize], m.verts[e.1 as usize]);
        let p = if fs.len() == 2 { (a + b + fp[fs[0]] + fp[fs[1]]) * 0.25 } else { (a + b) * 0.5 };
        eidx.insert(e, (nv + nf + epos.len()) as u32);
        epos.insert(e, p);
    }
    let mut elist: Vec<(u32, Vec3)> = eidx.iter().map(|(e, &i)| (i, epos[e])).collect();
    elist.sort_by_key(|x| x.0);
    verts.extend(elist.into_iter().map(|x| x.1));

    // update original vertices
    let vf = m.vert_faces();
    let mut vedges: Vec<Vec<Edge>> = vec![Vec::new(); nv];
    for &e in ef.keys() {
        vedges[e.0 as usize].push(e);
        vedges[e.1 as usize].push(e);
    }
    for v in 0..nv {
        let p = m.verts[v];
        let es = &vedges[v];
        if es.is_empty() {
            continue;
        }
        let boundary: Vec<&Edge> = es.iter().filter(|e| ef[*e].len() == 1).collect();
        if !boundary.is_empty() {
            if boundary.len() == 2 {
                let mut s = Vec3::ZERO;
                for e in boundary {
                    let o = if e.0 as usize == v { e.1 } else { e.0 };
                    s += m.verts[o as usize];
                }
                verts[v] = (p * 6.0 + s) / 8.0;
            }
            continue;
        }
        let n = es.len() as f32;
        let f_avg = vf[v].iter().map(|&fi| fp[fi]).sum::<Vec3>() / vf[v].len() as f32;
        let r_avg = es.iter().map(|e| (m.verts[e.0 as usize] + m.verts[e.1 as usize]) * 0.5).sum::<Vec3>() / n;
        verts[v] = (f_avg + r_avg * 2.0 + p * (n - 3.0)) / n;
    }
    let mut faces = Vec::new();
    for (fi, f) in m.faces.iter().enumerate() {
        let k = f.len();
        for i in 0..k {
            let prev = f[(i + k - 1) % k];
            let cur = f[i];
            let next = f[(i + 1) % k];
            faces.push(vec![cur, eidx[&ekey(cur, next)], (nv + fi) as u32, eidx[&ekey(prev, cur)]]);
        }
    }
    Mesh { verts, faces }
}

/// Simplify by vertex clustering. `ratio` ~ fraction of vertices kept.
pub fn decimate(m: &Mesh, ratio: f32) -> Mesh {
    if ratio >= 0.999 || m.verts.len() < 8 {
        return m.clone();
    }
    let target = ((m.verts.len() as f32 * ratio) as usize).max(4);
    let (lo, hi) = m.bounds();
    let ext = (hi - lo).max_element().max(1e-6);
    let cell = |p: Vec3, cs: f32| {
        let q = (p - lo) / cs;
        (q.x as i32, q.y as i32, q.z as i32)
    };
    let count = |cs: f32| -> usize {
        let mut s = HashSet::new();
        for v in &m.verts {
            s.insert(cell(*v, cs));
        }
        s.len()
    };
    let (mut a, mut b) = (ext / 2048.0, ext * 2.0);
    for _ in 0..16 {
        let mid = (a + b) * 0.5;
        if count(mid) > target { a = mid } else { b = mid }
    }
    let cs = b;
    let mut ids: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut sums: Vec<(Vec3, f32)> = Vec::new();
    let mut map = Vec::with_capacity(m.verts.len());
    for v in &m.verts {
        let c = cell(*v, cs);
        let id = *ids.entry(c).or_insert_with(|| {
            sums.push((Vec3::ZERO, 0.0));
            (sums.len() - 1) as u32
        });
        sums[id as usize].0 += *v;
        sums[id as usize].1 += 1.0;
        map.push(id);
    }
    let mut seen: HashSet<Vec<u32>> = HashSet::new();
    let mut faces = Vec::new();
    for f in &m.faces {
        let mut nf: Vec<u32> = f.iter().map(|&i| map[i as usize]).collect();
        nf.dedup();
        while nf.len() > 1 && nf[0] == *nf.last().unwrap() {
            nf.pop();
        }
        if nf.len() < 3 {
            continue;
        }
        let mut key = nf.clone();
        key.sort_unstable();
        key.dedup();
        if key.len() < 3 || !seen.insert(key) {
            continue;
        }
        faces.push(nf);
    }
    let mut out = Mesh { verts: sums.iter().map(|(s, n)| *s / *n).collect(), faces };
    out.compact();
    out
}

pub fn smooth(m: &Mesh, iterations: u32, factor: f32) -> Mesh {
    let nb = m.neighbors();
    let mut v = m.verts.clone();
    for _ in 0..iterations {
        let prev = v.clone();
        for i in 0..v.len() {
            if nb[i].is_empty() {
                continue;
            }
            let avg = nb[i].iter().map(|&j| prev[j as usize]).sum::<Vec3>() / nb[i].len() as f32;
            v[i] = prev[i].lerp(avg, factor);
        }
    }
    Mesh { verts: v, faces: m.faces.clone() }
}

fn orient(m: &Mesh, poly: &mut Vec<u32>, reference: Vec3) {
    if m.face_normal(poly).dot(reference) < 0.0 {
        poly.reverse();
    }
}

/// Chamfer-style bevel of every edge (1 segment). Combine with Subsurf for round edges.
pub fn bevel(m: &Mesh, width: f32) -> Mesh {
    let mut out = Mesh::default();
    let mut off = Vec::with_capacity(m.faces.len());
    for f in &m.faces {
        off.push(out.verts.len() as u32);
        let k = f.len();
        let minlen = (0..k)
            .map(|i| m.verts[f[i] as usize].distance(m.verts[f[(i + 1) % k] as usize]))
            .fold(f32::MAX, f32::min);
        let w = width.min(minlen * 0.45);
        for i in 0..k {
            let p = m.verts[f[i] as usize];
            let a = (m.verts[f[(i + k - 1) % k] as usize] - p).normalize_or_zero();
            let b = (m.verts[f[(i + 1) % k] as usize] - p).normalize_or_zero();
            out.verts.push(p + (a + b) * w);
        }
    }
    let c = |fi: usize, i: usize| off[fi] + (i % m.faces[fi].len()) as u32;
    // inner faces
    for (fi, f) in m.faces.iter().enumerate() {
        out.faces.push((0..f.len()).map(|i| c(fi, i)).collect());
    }
    // directed edge -> (face, corner)
    let mut dir: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    for (fi, f) in m.faces.iter().enumerate() {
        for i in 0..f.len() {
            dir.insert((f[i], f[(i + 1) % f.len()]), (fi, i));
        }
    }
    // edge quads
    for (fi, f) in m.faces.iter().enumerate() {
        let k = f.len();
        for i in 0..k {
            let (a, b) = (f[i], f[(i + 1) % k]);
            if a < b {
                if let Some(&(gi, j)) = dir.get(&(b, a)) {
                    let mut q = vec![c(fi, i), c(fi, i + 1), c(gi, j), c(gi, j + 1)];
                    let r = m.face_normal(f) + m.face_normal(&m.faces[gi]);
                    orient(&out, &mut q, r);
                    out.faces.push(q);
                }
            }
        }
    }
    // vertex caps
    let vfaces = m.vert_faces();
    let mut done = vec![false; m.verts.len()];
    for (fi, f) in m.faces.iter().enumerate() {
        for i in 0..f.len() {
            let v = f[i];
            if done[v as usize] {
                continue;
            }
            done[v as usize] = true;
            let (mut cf, mut ci) = (fi, i);
            let mut poly = Vec::new();
            let mut closed = false;
            for _ in 0..64 {
                poly.push(c(cf, ci));
                let fv = &m.faces[cf];
                let next = fv[(ci + 1) % fv.len()];
                match dir.get(&(next, v)) {
                    Some(&(g, j)) => {
                        let gc = (j + 1) % m.faces[g].len();
                        if g == fi && gc == i {
                            closed = true;
                            break;
                        }
                        cf = g;
                        ci = gc;
                    }
                    None => break,
                }
            }
            if closed && poly.len() >= 3 {
                let mut r = Vec3::ZERO;
                for &fj in &vfaces[v as usize] {
                    r += m.face_normal(&m.faces[fj]);
                }
                orient(&out, &mut poly, r);
                out.faces.push(poly);
            }
        }
    }
    out
}



/// Caps closed boundary edge loops. Open chains and non-manifold boundaries are left untouched.
pub fn fill_holes(m: &Mesh) -> Mesh {
    let mut out = m.clone();
    let edge_faces = m.edge_faces();
    let mut directed = Vec::<(u32, u32)>::new();
    for face in &m.faces {
        if face.len() < 3 { continue; }
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            if edge_faces.get(&ekey(a, b)).map_or(false, |faces| faces.len() == 1) {
                // Reverse the existing boundary edge so the cap winding opposes the side face.
                directed.push((b, a));
            }
        }
    }
    let mut used = vec![false; directed.len()];
    let mut caps = Vec::<Vec<u32>>::new();
    for start_idx in 0..directed.len() {
        if used[start_idx] { continue; }
        let start = directed[start_idx].0;
        let mut loop_verts = vec![start];
        let mut current = directed[start_idx].1;
        used[start_idx] = true;
        let mut closed = current == start;
        let mut guard = 0usize;
        while !closed && guard <= directed.len() {
            loop_verts.push(current);
            let next = directed.iter().enumerate().find(|(idx, edge)| !used[*idx] && edge.0 == current);
            if let Some((idx, edge)) = next {
                used[idx] = true;
                current = edge.1;
                closed = current == start;
            } else { break; }
            guard += 1;
        }
        if closed && loop_verts.len() >= 3 {
            // A boundary edge belongs to one surface only; reject degenerate loops.
            let mut unique = std::collections::HashSet::new();
            if loop_verts.iter().all(|v| unique.insert(*v)) {
                caps.push(loop_verts);
            }
        }
    }
    out.faces.extend(caps);
    out
}
