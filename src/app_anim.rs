/// Critically/under-damped spring state matching Nusa's physics loop (8x substepped).
#[derive(Debug, Clone, Copy)]
pub struct SpringVal {
    pub val: f32,
    pub target: f32,
    pub vel: f32,
}

impl SpringVal {
    pub fn new(v: f32) -> Self {
        Self {
            val: v,
            target: v,
            vel: 0.0,
        }
    }

    pub fn set_immediate(&mut self, v: f32) {
        self.val = v;
        self.target = v;
        self.vel = 0.0;
    }

    pub fn step(&mut self, dt: f32, fast: bool) -> bool {
        self.step_kd(dt, 230.0, 19.0, fast)
    }

    /// Advances the spring using explicit stiffness `k` and damping `d` with 8 substeps per frame.
    pub fn step_kd(&mut self, dt: f32, k: f32, d: f32, fast: bool) -> bool {
        let diff = self.target - self.val;
        if diff.abs() < 0.08 && self.vel.abs() < 0.15 {
            let moved = (self.val - self.target).abs() > 0.005;
            self.val = self.target;
            self.vel = 0.0;
            return moved;
        }
        let (stiff, damp) = if fast { (k * 1.55, d * 1.24) } else { (k, d) };
        const SUBSTEPS: usize = 8;
        let sdt = dt.clamp(0.001, 0.05) / SUBSTEPS as f32;
        for _ in 0..SUBSTEPS {
            let acc = stiff * (self.target - self.val) - damp * self.vel;
            self.vel += acc * sdt;
            self.val += self.vel * sdt;
        }
        true
    }
}

/// Nusa spring constants matching `assets_film.js` / `assets_cards.js` / `assets_new14.js`.
pub mod nusa_springs {
    pub const RESIZE: (f32, f32) = (230.0, 19.0);
    pub const OPEN_PAGE: (f32, f32) = (300.0, 25.6);
    pub const CLOSE_NOTCH: (f32, f32) = (420.0, 32.8);
    pub const DETACH: (f32, f32) = (170.0, 15.5);
    pub const ASK_CAPSULE: (f32, f32) = (300.0, 30.0);
    pub const CONTENT_FADE: (f32, f32) = (110.0, 21.0);
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}
