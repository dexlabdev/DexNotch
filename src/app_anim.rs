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

    pub fn step(&mut self, dt: f32, fast: bool) -> bool {
        let diff = self.target - self.val;
        if diff.abs() < 0.25 && self.vel.abs() < 0.5 {
            let moved = (self.val - self.target).abs() > 0.01;
            self.val = self.target;
            self.vel = 0.0;
            return moved;
        }
        let stiffness = if fast { 360.0 } else { 220.0 };
        let damping = if fast { 30.0 } else { 23.0 };
        let acc = stiffness * diff - damping * self.vel;
        self.vel += acc * dt;
        self.val += self.vel * dt;
        true
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}
