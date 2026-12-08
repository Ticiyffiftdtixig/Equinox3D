//! Edit-mode operators: extrude, inset, loop cut, knife, merge, fill, ...
use crate::mesh::*;
use glam::{Vec2, Vec3};
use std::collections::{HashMap, HashSet};

fn clean_face(f: &mut Vec<u32>) {
    f.dedup();
    while f.len() > 1 && f[0] == *f.last().unwrap() {
        f.pop();
    }
}

/// Extrude selected faces (region) or edges. Returns local-space direction hint.
pub fn extrude(m: &mut Mesh, sel: &mut Selection) -> Option<Vec3> {
    let sf: Vec<usize> = sel.f.iter().enumerate().filter(|(_, &s)| s).map(|(i, _)| i).collect();
    if !sf.is_empty() {
        let mut count: HashMap<Edge, u32> = HashMap::new();
        for &fi in &sf {
            let f = &m.faces[fi];
            for i in 0..f.len() {
                *count.entry(ekey(f[i], f[(i + 1) % f.len()])).or_default() += 1;
            }
        }
        let mut map: HashMap<u32, u32> = HashMap::new();
        for &fi in &sf {
            for &v in &m.faces[fi].clone() {
                if !map.contains_key(&v) {
                    let p = m.verts[v as usize];
                    map.insert(v, m.verts.len() as u32);
                    m.verts.push(p);
                }
            }
        }
        let mut dir = Vec3::ZERO;
        let mut walls = Vec::new();
        for &fi in &sf {
            let f = m.faces[fi].clone();
            dir += m.face_normal(&f);
            let k = f.len();
            for i in 0..k {
                let (a, b) = (f[i], f[(i + 1) % k]);
                if count[&ekey(a, b)] == 1 {
                    walls.push(vec![a, b, map[&b], map[&a]]);
                }
            }
        }
        for &fi in &sf {
            for v in m.faces[fi].iter_mut() {
                *v = map[v];
            }
        }
        m.faces.extend(walls);
        m.compact();
        let mut ns = Selection::new(m);
        for fi in sf {
            ns.f[fi] = true;
        }
        ns.flush(m, SelMode::Face);
        *sel = ns;
        return Some(dir.normalize_or_zero());
    }
    let es: Vec<Edge> = sel.e.iter().copied().collect();
    if es.is_empty() {
        return None;
    }
    let ef = m.edge_faces();
    let mut map: HashMap<u32, u32> = HashMap::new();
    for &(a, b) in &es {
        for v in [a, b] {
            if !map.contains_key(&v) {
                let p = m.verts[v as usize];
                map.insert(v, m.verts.len() as u32);
                m.verts.push(p);
            }
        }
    }
    let mut dir = Vec3::ZERO;
    let mut ne = HashSet::new();
    for &(a, b) in &es {
        let (na, nb) = (map[&a], map[&b]);
        let mut wall = vec![a, b, nb, na];
        if let Some(fs) = ef.get(&(a, b)) {
            if let Some(&fi) = fs.first() {
                let f = m.faces[fi].clone();
                dir += m.face_normal(&f);
                let k = f.len();
                for i in 0..k {
                    if f[i] == a && f[(i + 1) % k] == b {
                        wall = vec![b, a, na, nb];
                    }
                }
            }
        }
        m.faces.push(wall);
        ne.insert(ekey(na, nb));
    }
    let mut ns = Selection::new(m);
    ns.e = ne;
    ns.flush(m, SelMode::Edge);
    *sel = ns;
    Some(dir.normalize_or_zero())
}

/// Individual-face inset. `amount` in 0..1 (fraction toward the face center).
pub fn inset(m: &mut Mesh, sel: &mut Selection, amount: f32) -> bool {
    let sf: Vec<usize> = sel.f.iter().enumerate().filter(|(_, &s)| s).map(|(i, _)| i).collect();
    if sf.is_empty() {
        return false;
    }
    let mut walls = Vec::new();
    for &fi in &sf {
        let f = m.faces[fi].clone();
        let c = m.face_center(&f);
        let k = f.len();
        let mut inner = Vec::with_capacity(k);
        for &v in &f {
            let p = m.verts[v as usize];
            inner.push(m.verts.len() as u32);
            m.verts.push(p + (c - p) * amount);
        }
        for i in 0..k {
            let j = (i + 1) % k;
            walls.push(vec![f[i], f[j], inner[j], inner[i]]);
        }
        m.faces[fi] = inner;
    }
    m.faces.extend(walls);
    let mut ns = Selection::new(m);
    for fi in sf {
        ns.f[fi] = true;
    }
    ns.flush(m, SelMode::Face);
    *sel = ns;
    true
}

pub fn delete(m: &mut Mesh, sel: &mut Selection, mode: SelMode) {
    let mut keep = Vec::with_capacity(m.faces.len());
    for (i, f) in m.faces.iter().enumerate() {
        let k = f.len();
        let kill = match mode {
            SelMode::Vert => f.iter().any(|&v| sel.v[v as usize]),
            SelMode::Edge => (0..k).any(|j| sel.e.contains(&ekey(f[j], f[(j + 1) % k]))),
            SelMode::Face => sel.f[i],
        };
        if !kill {
            keep.push(f.clone());
        }
    }
    m.faces = keep;
    m.compact();
    *sel = Selection::new(m);
}

pub fn merge_center(m: &mut Mesh, sel: &mut Selection) -> bool {
    let vs = sel.verts();
    if vs.len() < 2 {
        return false;
    }
    let c = vs.iter().map(|&v| m.verts[v as usize]).sum::<Vec3>() / vs.len() as f32;
    let keep = vs[0];
    m.verts[keep as usize] = c;
    let set: HashSet<u32> = vs.iter().copied().collect();
    for f in &mut m.faces {
        for v in f.iter_mut() {
            if set.contains(v) {
                *v = keep;
            }
        }
        clean_face(f);
    }
    m.faces.retain(|f| f.len() >= 3);
    let map = m.compact_map();
    let mut ns = Selection::new(m);
    if map[keep as usize] != u32::MAX {
        ns.v[map[keep as usize] as usize] = true;
    }
    ns.flush(m, SelMode::Vert);
    *sel = ns;
    true
}

fn find(p: &mut Vec<u32>, x: u32) -> u32 {
    let mut r = x;
    while p[r as usize] != r {
        r = p[r as usize];
    }
    let mut c = x;
    while p[c as usize] != r {
        let n = p[c as usize];
        p[c as usize] = r;
        c = n;
    }
    r
}

/// Merge by distance ("remove doubles"). Works on selected verts, or all if nothing is selected.
pub fn merge_by_distance(m: &mut Mesh, sel: &mut Selection, thr: f32) -> usize {
    let n = m.verts.len();
    let only_sel = sel.any();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    let inv = 1.0 / thr.max(1e-9);
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    let cell = |p: Vec3| ((p.x * inv).floor() as i32, (p.y * inv).floor() as i32, (p.z * inv).floor() as i32);
    for i in 0..n as u32 {
        if only_sel && !sel.v[i as usize] {
            continue;
        }
        let p = m.verts[i as usize];
        let c = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(l) = grid.get(&(c.0 + dx, c.1 + dy, c.2 + dz)) {
                        for &j in l {
                            if m.verts[j as usize].distance(p) <= thr {
                                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                                if a != b {
                                    parent[a as usize] = b;
                                }
                            }
                        }
                    }
                }
            }
        }
        grid.entry(c).or_default().push(i);
    }
    let roots: Vec<u32> = (0..n as u32).map(|i| find(&mut parent, i)).collect();
    let removed = (0..n).filter(|&i| roots[i] != i as u32).count();
    for f in &mut m.faces {
        for v in f.iter_mut() {
            *v = roots[*v as usize];
        }
        clean_face(f);
    }
    m.faces.retain(|f| f.len() >= 3);
    m.compact();
    *sel = Selection::new(m);
    removed
}

/// Create one face from selected vertices (ordered by angle around their center).
pub fn fill(m: &mut Mesh, sel: &mut Selection) -> bool {
    let vs = sel.verts();
    if vs.len() < 3 {
        return false;
    }
    let pts: Vec<Vec3> = vs.iter().map(|&v| m.verts[v as usize]).collect();
    let c = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    let mut n = Vec3::ZERO;
    for i in 0..pts.len() {
        n += (pts[i] - c).cross(pts[(i + 1) % pts.len()] - c);
    }
    if n.length() < 1e-9 {
        // fallback: best of triples
        for i in 1..pts.len() - 1 {
            let t = (pts[i] - pts[0]).cross(pts[i + 1] - pts[0]);
            if t.length() > n.length() {
                n = t;
            }
        }
    }
    let n = n.normalize_or_zero();
    if n == Vec3::ZERO {
        return false;
    }
    let u = (pts[0] - c).normalize_or_zero();
    let w = n.cross(u);
    let mut order: Vec<(f32, u32)> = vs
        .iter()
        .map(|&v| {
            let d = m.verts[v as usize] - c;
            (d.dot(w).atan2(d.dot(u)), v)
        })
        .collect();
    order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    m.faces.push(order.into_iter().map(|x| x.1).collect());
    let mut ns = Selection::new(m);
    *ns.f.last_mut().unwrap() = true;
    ns.flush(m, SelMode::Face);
    *sel = ns;
    true
}

pub fn flip_normals(m: &mut Mesh, sel: &Selection) {
    for (i, f) in m.faces.iter_mut().enumerate() {
        if sel.f[i] {
            f.reverse();
        }
    }
}

pub fn triangulate(m: &mut Mesh, sel: &mut Selection) {
    let all = !sel.f.iter().any(|&x| x);
    let mut out = Vec::new();
    for (i, f) in m.faces.iter().enumerate() {
        if (all || sel.f[i]) && f.len() > 3 {
            for j in 1..f.len() - 1 {
                out.push(vec![f[0], f[j], f[j + 1]]);
            }
        } else {
            out.push(f.clone());
        }
    }
    m.faces = out;
    *sel = Selection::new(m);
}

/// Make face winding consistent and pointing outward (Shift+N).
pub fn recalc_normals(m: &mut Mesh) {
    let ef = m.edge_faces();
    let mut done = vec![false; m.faces.len()];
    for start in 0..m.faces.len() {
        if done[start] {
            continue;
        }
        done[start] = true;
        let mut comp = vec![start];
        let mut q = vec![start];
        while let Some(f) = q.pop() {
            let fv = m.faces[f].clone();
            let k = fv.len();
            for i in 0..k {
                let (a, b) = (fv[i], fv[(i + 1) % k]);
                if let Some(list) = ef.get(&ekey(a, b)) {
                    for &g in list {
                        if g == f || done[g] {
                            continue;
                        }
                        let gv = &m.faces[g];
                        let kg = gv.len();
                        let same_dir = (0..kg).any(|j| gv[j] == a && gv[(j + 1) % kg] == b);
                        if same_dir {
                            m.faces[g].reverse();
                        }
                        done[g] = true;
                        comp.push(g);
                        q.push(g);
                    }
                }
            }
        }
        let mut vol = 0.0;
        for &f in &comp {
            let fv = &m.faces[f];
            for j in 1..fv.len().saturating_sub(1) {
                let (p0, p1, p2) = (m.verts[fv[0] as usize], m.verts[fv[j] as usize], m.verts[fv[j + 1] as usize]);
                vol += p0.dot(p1.cross(p2));
            }
        }
        if vol < 0.0 {
            for &f in &comp {
                m.faces[f].reverse();
            }
        }
    }
}

// ---------------- loop cut ----------------

/// Walk the quad ring through `start`. Returns ring edges and the quads in the ring.
pub fn ring(m: &Mesh, ef: &HashMap<Edge, Vec<usize>>, start: Edge) -> Option<(HashSet<Edge>, Vec<usize>)> {
    let first = ef.get(&start)?;
    let mut edges = HashSet::new();
    edges.insert(start);
    let mut faces = Vec::new();
    let mut seen = HashSet::new();
    for &f0 in first {
        let (mut f, mut e) = (f0, start);
        loop {
            if m.faces[f].len() != 4 || !seen.insert(f) {
                break;
            }
            faces.push(f);
            let fv = &m.faces[f];
            let i = match (0..4).find(|&i| ekey(fv[i], fv[(i + 1) % 4]) == e) {
                Some(i) => i,
                None => break,
            };
            let opp = ekey(fv[(i + 2) % 4], fv[(i + 3) % 4]);
            edges.insert(opp);
            match ef.get(&opp).and_then(|l| l.iter().copied().find(|&g| g != f)) {
                Some(g) => {
                    f = g;
                    e = opp;
                }
                None => break,
            }
        }
    }
    if faces.is_empty() { None } else { Some((edges, faces)) }
}

/// Preview segments (local space) of where a loop cut would go.
pub fn ring_preview(m: &Mesh, ef: &HashMap<Edge, Vec<usize>>, start: Edge) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    if let Some((edges, faces)) = ring(m, ef, start) {
        for fi in faces {
            let f = &m.faces[fi];
            let mids: Vec<Vec3> = (0..4)
                .filter(|&i| edges.contains(&ekey(f[i], f[(i + 1) % 4])))
                .map(|i| (m.verts[f[i] as usize] + m.verts[f[(i + 1) % 4] as usize]) * 0.5)
                .collect();
            if mids.len() >= 2 {
                out.push((mids[0], mids[1]));
            }
        }
    }
    out
}

pub fn loop_cut(m: &mut Mesh, sel: &mut Selection, start: Edge, cuts: usize) -> bool {
    let ef = m.edge_faces();
    let (edges, qfaces) = match ring(m, &ef, start) {
        Some(r) => r,
        None => return false,
    };
    let mut pts: HashMap<Edge, Vec<u32>> = HashMap::new();
    for &e in &edges {
        let (a, b) = (m.verts[e.0 as usize], m.verts[e.1 as usize]);
        let mut v = Vec::new();
        for k in 1..=cuts {
            let t = k as f32 / (cuts + 1) as f32;
            v.push(m.verts.len() as u32);
            m.verts.push(a.lerp(b, t));
        }
        pts.insert(e, v);
    }
    let get = |a: u32, b: u32, k: usize| -> u32 {
        let p = &pts[&ekey(a, b)];
        if a < b { p[k] } else { p[cuts - 1 - k] }
    };
    let qset: HashSet<usize> = qfaces.iter().copied().collect();
    let old = std::mem::take(&mut m.faces);
    let mut new_faces = Vec::new();
    let mut new_edges = HashSet::new();
    for (fi, f) in old.into_iter().enumerate() {
        if qset.contains(&fi) {
            let i = (0..4).find(|&i| edges.contains(&ekey(f[i], f[(i + 1) % 4]))).unwrap();
            let (a, b, c, d) = (f[i], f[(i + 1) % 4], f[(i + 2) % 4], f[(i + 3) % 4]);
            let p = |j: usize| if j == 0 { a } else if j == cuts + 1 { b } else { get(a, b, j - 1) };
            let q = |j: usize| if j == 0 { d } else if j == cuts + 1 { c } else { get(d, c, j - 1) };
            for j in 0..=cuts {
                new_faces.push(vec![p(j), p(j + 1), q(j + 1), q(j)]);
            }
            for j in 1..=cuts {
                new_edges.insert(ekey(p(j), q(j)));
            }
        } else {
            let k = f.len();
            let mut nf = Vec::new();
            for i in 0..k {
                let (a, b) = (f[i], f[(i + 1) % k]);
                nf.push(a);
                if pts.contains_key(&ekey(a, b)) {
                    for kk in 0..cuts {
                        nf.push(get(a, b, kk));
                    }
                }
            }
            new_faces.push(nf);
        }
    }
    m.faces = new_faces;
    let mut ns = Selection::new(m);
    ns.e = new_edges;
    ns.flush(m, SelMode::Edge);
    *sel = ns;
    true
}

// ---------------- knife (cut through) ----------------

fn isect(p: Vec2, r: Vec2, q: Vec2, s: Vec2) -> Option<(f32, f32)> {
    let rxs = r.perp_dot(s);
    if rxs.abs() < 1e-9 {
        return None;
    }
    let qp = q - p;
    Some((qp.perp_dot(s) / rxs, qp.perp_dot(r) / rxs))
}

pub fn knife(m: &mut Mesh, sel: &mut Selection, p0: Vec2, p1: Vec2, project: &dyn Fn(Vec3) -> Option<Vec2>) -> usize {
    let mut newv: HashMap<Edge, u32> = HashMap::new();
    for (a, b) in m.edges() {
        if let (Some(sa), Some(sb)) = (project(m.verts[a as usize]), project(m.verts[b as usize])) {
            if let Some((t, u)) = isect(sa, sb - sa, p0, p1 - p0) {
                if t > 0.001 && t < 0.999 && (0.0..=1.0).contains(&u) {
                    let p = m.verts[a as usize].lerp(m.verts[b as usize], t);
                    newv.insert((a, b), m.verts.len() as u32);
                    m.verts.push(p);
                }
            }
        }
    }
    if newv.is_empty() {
        return 0;
    }
    let old = std::mem::take(&mut m.faces);
    let mut out = Vec::new();
    for f in old {
        let k = f.len();
        let mut nf = Vec::new();
        let mut cutpos = Vec::new();
        for i in 0..k {
            nf.push(f[i]);
            if let Some(&nv) = newv.get(&ekey(f[i], f[(i + 1) % k])) {
                cutpos.push(nf.len());
                nf.push(nv);
            }
        }
        if cutpos.len() == 2 {
            let (i, j) = (cutpos[0], cutpos[1]);
            let n = nf.len();
            if j != i + 1 && !(i == 0 && j == n - 1) {
                out.push(nf[i..=j].to_vec());
                let mut second = nf[j..].to_vec();
                second.extend_from_slice(&nf[..=i]);
                out.push(second);
                continue;
            }
        }
        out.push(nf);
    }
    m.faces = out;
    let count = newv.len();
    let mut ns = Selection::new(m);
    for &v in newv.values() {
        ns.v[v as usize] = true;
    }
    ns.flush(m, SelMode::Vert);
    *sel = ns;
    count
}

// ---------------- selection helpers ----------------

pub fn edge_loop(m: &Mesh, start: Edge) -> HashSet<Edge> {
    let ef = m.edge_faces();
    let nb = m.neighbors();
    let mut out = HashSet::new();
    out.insert(start);
    for &(from, to) in &[(start.0, start.1), (start.1, start.0)] {
        let (mut u, mut v) = (from, to);
        for _ in 0..200_000 {
            let nbv = &nb[v as usize];
            if nbv.len() != 4 {
                break;
            }
            let mut side = HashSet::new();
            if let Some(fs) = ef.get(&ekey(u, v)) {
                for &fi in fs {
                    let f = &m.faces[fi];
                    let k = f.len();
                    for i in 0..k {
                        if f[i] == v {
                            side.insert(f[(i + 1) % k]);
                            side.insert(f[(i + k - 1) % k]);
                        }
                    }
                }
            }
            side.remove(&u);
            match nbv.iter().copied().find(|&w| w != u && !side.contains(&w)) {
                Some(w) => {
                    if !out.insert(ekey(v, w)) {
                        break;
                    }
                    u = v;
                    v = w;
                }
                None => break,
            }
        }
    }
    out
}

pub fn select_linked(m: &Mesh, sel: &mut Selection) {
    let nb = m.neighbors();
    let mut stack: Vec<u32> = sel.verts();
    while let Some(v) = stack.pop() {
        for &w in &nb[v as usize] {
            if !sel.v[w as usize] {
                sel.v[w as usize] = true;
                stack.push(w);
            }
        }
    }
}
