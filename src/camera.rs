use glam::{Mat4, Vec2, Vec3};

#[derive(Clone)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub ortho: bool,
    pub fov: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: Vec3::ZERO, yaw: -0.9, pitch: 0.5, dist: 9.0, ortho: false, fov: 0.7 }
    }
}

impl Camera {
    pub fn dir(&self) -> Vec3 {
        Vec3::new(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin())
    }
    pub fn eye(&self) -> Vec3 {
        self.target + self.dir() * self.dist
    }
    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Z)
    }
    pub fn proj(&self, aspect: f32) -> Mat4 {
        let near = (self.dist * 0.01).max(0.005);
        let far = self.dist * 200.0 + 100.0;
        if self.ortho {
            let h = self.dist * (self.fov * 0.5).tan();
            Mat4::orthographic_rh_gl(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            Mat4::perspective_rh_gl(self.fov, aspect, near, far)
        }
    }
    pub fn forward(&self) -> Vec3 {
        -self.dir()
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx;
        self.pitch = (self.pitch + dy).clamp(-1.5607, 1.5607);
    }
    pub fn units_per_px(&self, h: f32, pivot: Vec3) -> f32 {
        let depth = if self.ortho { self.dist } else { (pivot - self.eye()).dot(self.forward()).max(0.01) };
        2.0 * depth * (self.fov * 0.5).tan() / h.max(1.0)
    }
    pub fn pan(&mut self, dx: f32, dy: f32, h: f32) {
        let inv = self.view().inverse();
        let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
        let s = self.units_per_px(h, self.target);
        self.target += (-right * dx + up * dy) * s;
    }
    pub fn zoom(&mut self, factor: f32) {
        self.dist = (self.dist / factor).clamp(0.02, 5000.0);
    }
    pub fn look_along(&mut self, dir_from_target: Vec3) {
        let d = dir_from_target.normalize_or_zero();
        if d == Vec3::ZERO {
            return;
        }
        self.pitch = d.z.clamp(-1.0, 1.0).asin().clamp(-1.5607, 1.5607);
        if d.x.abs() > 1e-4 || d.y.abs() > 1e-4 {
            self.yaw = d.y.atan2(d.x);
        }
    }
    pub fn frame(&mut self, center: Vec3, radius: f32) {
        self.target = center;
        self.dist = (radius.max(0.05) / (self.fov * 0.5).tan()) * 1.3;
    }
}

/// Screen projection helper for one frame. Coordinates are absolute egui points.
#[derive(Clone, Copy)]
pub struct Viewport {
    pub min: Vec2,
    pub size: Vec2,
    pub vp: Mat4,
}

impl Viewport {
    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let c = self.vp * p.extend(1.0);
        if c.w <= 1e-6 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(Vec2::new(self.min.x + (n.x * 0.5 + 0.5) * self.size.x, self.min.y + (1.0 - (n.y * 0.5 + 0.5)) * self.size.y))
    }
    /// World-space ray (origin, direction) through a screen point.
    pub fn ray(&self, s: Vec2) -> (Vec3, Vec3) {
        let inv = self.vp.inverse();
        let nx = (s.x - self.min.x) / self.size.x * 2.0 - 1.0;
        let ny = 1.0 - (s.y - self.min.y) / self.size.y * 2.0;
        let a = inv * glam::Vec4::new(nx, ny, -1.0, 1.0);
        let b = inv * glam::Vec4::new(nx, ny, 1.0, 1.0);
        let (a, b) = (a.truncate() / a.w, b.truncate() / b.w);
        (a, (b - a).normalize_or_zero())
    }
}

pub fn ray_tri(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let t = o - a;
    let u = t.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = t.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = e2.dot(q) * inv;
    if dist > 0.0 { Some(dist) } else { None }
}
