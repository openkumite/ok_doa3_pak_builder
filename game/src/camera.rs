//! The fight's camera: beside the two, as near as both fit, round what stands in its way.
use crate::ground::Ground;
use glam::{Vec2, Vec3};

pub const FOV: f32 = 0.62;
/// The game's own framing: metres of picture beside the two, how near and how far it goes, how high it looks.
const BESIDE: f32 = 0.75;
const NEAR: f32 = 3.5;
const FAR: f32 = 12.;
const HIGH: f32 = 0.925;
/// How near a wall it gets.
const CLEAR: f32 = 0.35;

#[derive(Clone, Copy, Default)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    /// How far it has gone round the two, from beside them.
    turn: f32,
    set: bool,
}

/// What it is to show.
pub struct Shot {
    /// The two, on the floor.
    pub at: [Vec2; 2],
    /// From the left of the picture to the right.
    pub line: Vec2,
    /// The floor between them, and the higher one's head over it.
    pub floor: f32,
    pub top: f32,
    /// How far round it would like to be, how much nearer (1: as usual), and how much higher.
    pub turn: f32,
    pub zoom: f32,
    pub high: f32,
}

impl Camera {
    /// The next one is there at once.
    pub fn cut(&mut self) {
        self.set = false;
    }
    pub fn follow(&mut self, s: &Shot, ground: Option<&Ground>) {
        let mid = (s.at[0] + s.at[1]) * 0.5;
        let rise = (s.top - 1.8).max(0.);
        let gap = s.at[0].distance(s.at[1]);
        let d = ((gap + BESIDE) * 0.47 / (FOV * 0.5).tan()).max(1.8 + 2. * rise).clamp(NEAR, FAR) * s.zoom;
        let out = |turn: f32| Vec2::from_angle(turn).rotate(s.line.perp());
        // how much of the way out is free there, for the middle and for both of them
        let free = |turn: f32| {
            let eye = mid + out(turn) * (d + CLEAR);
            let [a, b] = s.at.map(|p| mid.lerp(p, 0.8));
            ground.map_or(1., |g| g.free(mid, eye).min(g.free(a, eye)).min(g.free(b, eye)))
        };
        // the nearest way round that is (a little too near is better than round); it changes its mind only for a better one
        let ways = (0..13).map(|i| s.turn + ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.16 } else { -0.16 });
        let cost = |t: &f32| (0.8 - free(*t)).max(0.) * 8. + (t - s.turn).abs() * 0.5 + (t - self.turn).abs();
        let goal = ways.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap_or(s.turn);
        self.turn = if self.set { self.turn + ((goal - self.turn) * 0.08).clamp(-0.03, 0.03) } else { goal };
        let away = out(self.turn);
        let wall = ground.map_or(1., |g| g.free(mid, mid + away * (d + CLEAR)));
        let d = ((d + CLEAR) * wall - CLEAR).max(1.6);
        let eye = mid + away * d;
        let up = s.floor + HIGH + s.high + (d - 5.).max(0.) * 0.25;
        let eye = Vec3::new(eye.x, up.max(ground.map_or(0., |g| g.height(eye)) + 0.35), eye.y);
        let target = Vec3::new(mid.x, s.floor + HIGH + 0.6 * rise, mid.y);
        if self.set {
            self.eye += (eye - self.eye) * 0.14;
            self.target += (target - self.target) * 0.2;
        } else {
            (self.eye, self.target, self.set) = (eye, target, true);
        }
        // (on its way it takes no short cut through a wall)
        if let Some(g) = ground {
            let (from, to) = (Vec2::new(self.target.x, self.target.z), Vec2::new(self.eye.x, self.eye.z));
            let part = g.free(from, to);
            if part < 1. {
                let p = from.lerp(to, (part - 0.1 / from.distance(to)).max(0.2));
                (self.eye.x, self.eye.z) = (p.x, p.y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_are_in_the_picture() {
        let shot = |gap: f32| Shot {
            at: [Vec2::new(-gap / 2., 0.), Vec2::new(gap / 2., 0.)],
            line: Vec2::X,
            floor: 2.,
            top: 1.7,
            turn: 0.,
            zoom: 1.,
            high: 0.,
        };
        let mut c = Camera::default();
        c.follow(&shot(1.2), None);
        assert!((c.eye.z - NEAR).abs() < 1e-3 && c.eye.y > 2.5 && c.target.y > 2.5, "{}", c.eye);
        for _ in 0..200 {
            c.follow(&shot(4.6), None);
        }
        // half the picture at 16:9 is wider than half the gap
        assert!((c.eye.z * (FOV / 2.).tan() * 16. / 9.) > 2.3 + 0.5);
    }
}
