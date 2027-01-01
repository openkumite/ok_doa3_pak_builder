//! The fight's camera: beside the fighters, as near as all fit, round what stands in its way.
use crate::{data::Look, ground::Ground};
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

pub const FOV: f32 = 0.62;
/// The game's own framing: metres of picture beside the two, how near and how far it goes, how high it looks.
const BESIDE: f32 = 0.75;
const NEAR: f32 = 3.5;
const FAR: f32 = 12.;
const HIGH: f32 = 0.925;
/// How near a wall it gets.
const CLEAR: f32 = 0.35;

/// The fall down the tower, as films of the game show it: ticks, where the camera is, how far it is turned to the right
/// from looking along -x, and up. (at 77 it cuts)
const TOWER: [(u16, [f32; 5]); 15] = [
    (0, [-4.5, -5.4, -29.6, -1.94, 0.49]),
    (27, [-6.6, -17., -39.7, -1.95, 0.69]),
    (76, [-10.9, -22.9, -42.8, -2.14, 0.75]),
    (77, [3.2, -46.5, -33.2, -0.21, 1.31]),
    (93, [3.8, -50.7, -33.4, -0.2, 1.26]),
    (101, [4.2, -52.9, -33.7, -0.2, 1.22]),
    // (past a shop's sign that hangs at 4.8)
    (115, [4.3, -57., -33.8, -0.19, 1.15]),
    (137, [4.3, -60.6, -34.4, -0.22, 1.05]),
    (145, [4.3, -61., -34.4, -0.2, 0.94]),
    (155, [4.4, -61., -34.3, -0.15, 0.82]),
    (162, [4.5, -61., -34.1, -0.08, 0.68]),
    (172, [5., -61., -33.8, 0.05, 0.38]),
    (180, [6.5, -61., -33.5, 0.14, 0.15]),
    (188, [9., -61., -33.2, 0.18, 0.06]),
    (196, [11.5, -61., -33., 0.2, 0.03]),
];

#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov: f32,
    /// How far it has gone round the two, from beside them.
    turn: f32,
    set: bool,
    /// It shows a winner.
    alone: bool,
}

/// What it is to show.
pub struct Shot {
    /// All of them, on the floor, and the middle between the two farthest apart.
    pub at: Vec<Vec2>,
    pub mid: Vec2,
    /// It is of one alone, whose face is to be seen: these others are not to stand before them.
    pub alone: Option<Vec<Vec2>>,
    /// From the left of the picture to the right.
    pub line: Vec2,
    /// The floor between them, and what of them is lowest and highest over it.
    pub floor: f32,
    pub low: f32,
    pub top: f32,
    /// How far round it would like to be, how much nearer (1: as usual), and how much higher.
    pub turn: f32,
    pub zoom: f32,
    pub high: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { eye: Vec3::ZERO, target: Vec3::ZERO, fov: FOV, turn: 0., set: false, alone: false }
    }
}
impl Camera {
    /// Where one at `at` who looks along `face` turns to be seen by all of `shots`: no further than it takes.
    pub fn room(at: Vec2, face: Vec2, shots: &[(Look, Look, u32)], ground: &Ground) -> Vec2 {
        let hidden = |face: Vec2| {
            let looks = shots.iter().flat_map(|(a, b, _)| [0., 0.25, 0.5, 0.75, 1.].map(|k| (a, b, k)));
            let free = looks.map(|(a, b, k)| {
                let [_, round, _, far, ..]: Look = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
                let (x, z) = (round * PI / 32768.).sin_cos();
                ground.sees(at, at + crate::data::ground(face, x, z) * (far + CLEAR))
            });
            free.map(|f| (0.9 - f).max(0.)).sum::<f32>()
        };
        let ways = (0..32).map(|i| ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.2 } else { -0.2 });
        let cost = |turn: &f32| hidden(Vec2::from_angle(*turn).rotate(face)) * 4. + turn.abs();
        let turn = ways.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap_or(0.);
        Vec2::from_angle(turn).rotate(face)
    }
    /// Tick `t` of `shots` at `at` over `floor`, of somebody who looks along `face`.
    pub fn show(
        &mut self,
        at: Vec3,
        floor: f32,
        face: Vec2,
        shots: &[(Look, Look, u32)],
        t: u32,
        ground: Option<&Ground>,
    ) {
        let mut t = t;
        let Some((a, b, part)) = shots.iter().enumerate().find_map(|(i, s)| {
            let here = t < s.2 || i + 1 == shots.len();
            let part = (t as f32 / s.2.max(1) as f32).min(1.);
            t = t.saturating_sub(s.2);
            here.then_some((s.0, s.1, part))
        }) else {
            return;
        };
        let [down, round, fov, far, aside, up, ahead] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part);
        let (down, round) = (down * PI / 32768., round * PI / 32768.);
        let flat = |x: f32, z: f32| {
            let v = crate::data::ground(face, x, z);
            Vec3::new(v.x, 0., v.y)
        };
        self.target = at + Vec3::Y * up + flat(aside, ahead);
        let way = flat(round.sin(), round.cos()) * down.cos() + Vec3::Y * down.sin();
        let free = ground.map_or(1., |g| {
            let eye = self.target + way * (far + CLEAR);
            g.sees(Vec2::new(self.target.x, self.target.z), Vec2::new(eye.x, eye.z))
        });
        self.eye = self.target + way * ((far + CLEAR) * free - CLEAR).max(0.8);
        let low = ground.map_or(floor, |g| g.height(Vec2::new(self.eye.x, self.eye.z)).max(floor));
        self.eye.y = self.eye.y.max(low + 0.2);
        (self.fov, self.set, self.alone, self.turn) = (fov.to_radians(), true, false, 0.);
    }
    /// Stands where both of `pairs` (who is to be seen best, and the other) are seen side by side all the time, if it can
    /// about `turn` round from beside `line`.
    pub fn beside(
        &mut self,
        pairs: &[[Vec2; 2]],
        turn: f32,
        zoom: f32,
        floor: f32,
        line: Vec2,
        ground: Option<&Ground>,
    ) {
        let all = || pairs.iter().flatten();
        let mid = all().sum::<Vec2>() / all().count().max(1) as f32;
        let wide = 2. * all().map(|p| p.distance(mid)).fold(0., f32::max);
        let d = ((wide + BESIDE) * 0.47 / (FOV * 0.5).tan()).clamp(NEAR, FAR) * zoom;
        let at = |turn: f32| mid + Vec2::from_angle(turn).rotate(line.perp()) * d;
        let cost = |t: &f32| {
            let eye = at(*t);
            let sees = |p: &Vec2| ground.is_none_or(|g| g.sees(*p, eye + (eye - mid) / d * CLEAR) > 0.95);
            let bad = |[a, b]: &[Vec2; 2]| {
                let (a, b) = (*a - eye, *b - eye);
                let apart = a.angle_to(b).abs();
                (0.3 - apart).max(0.) * 12. + (2. - a.length().min(b.length())).max(0.) * 3.
            };
            let hidden = all().filter(|p| !sees(p)).count() as f32 * 2.;
            (pairs.iter().map(bad).sum::<f32>() + hidden) / pairs.len() as f32 + (t - turn).abs() * 0.15
        };
        let ways = (0..40).map(|i| turn + ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.16 } else { -0.16 });
        let eye = at(ways.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap_or(turn));
        self.eye = Vec3::new(eye.x, (floor + HIGH).max(ground.map_or(floor, |g| g.height(eye)) + 0.35), eye.y);
        (self.fov, self.turn, self.set, self.alone) = (FOV, 0., true, false);
    }
    /// Turns after what is at `at` from where it stands; not if it has no place yet, or sees nothing from there.
    pub fn watch(&mut self, at: Vec3, ground: Option<&Ground>) -> bool {
        let (from, to) = (Vec2::new(self.eye.x, self.eye.z), Vec2::new(at.x, at.z));
        self.set &= from.distance(to) > 1.5 && ground.is_none_or(|g| g.sees(to, from) > 0.9);
        if self.set {
            self.target += (at - self.target) * 0.2;
        }
        self.set
    }
    /// The next one is there at once.
    pub fn cut(&mut self) {
        self.set = false;
    }
    /// Part `part` of the way from where it looked at who stands at `at` to where it looks now: round before them.
    pub fn swing(&mut self, (eye, target): (Vec3, Vec3), at: Vec2, part: f32) {
        let part = part * part * (3. - 2. * part);
        let out = |eye: Vec3| Vec2::new(eye.x, eye.z) - at;
        let (a, b) = (out(eye), out(self.eye));
        // (in between it goes near, not through who stands opposite)
        let far = (a.length() + (b.length() - a.length()) * part) * (1. - 0.5 * (PI * part).sin());
        let p = at + Vec2::from_angle(a.angle_to(b) * part).rotate(a.normalize_or(Vec2::X)) * far;
        self.eye = Vec3::new(p.x, eye.y + (self.eye.y - eye.y) * part, p.y);
        self.target = target.lerp(self.target, part);
    }
    pub fn follow(&mut self, s: &Shot, ground: Option<&Ground>) {
        // (to a winner at once: on the way round them it would be too near)
        if s.alone.is_some() != self.alone {
            (self.alone, self.set) = (s.alone.is_some(), false);
        }
        self.fov += (FOV - self.fov) * if self.set { 0.14 } else { 1. };
        let mid = s.mid;
        let rise = (s.top - 1.8).max(0.);
        let gap = 2. * s.at.iter().map(|p| p.distance(mid)).fold(0., f32::max);
        // (among more than two somebody stands nearer to it)
        let gap = if s.at.len() > 2 { gap * 1.25 } else { gap };
        let d = ((gap + BESIDE) * 0.47 / (FOV * 0.5).tan()).max(1.8 + 2. * rise).clamp(NEAR, FAR) * s.zoom;
        let out = |turn: f32| Vec2::from_angle(turn).rotate(s.line.perp());
        // how much of the way out is free there, for the middle and for both of them
        let free = |turn: f32| {
            let eye = mid + out(turn) * (d + CLEAR);
            ground.map_or(1., |g| s.at.iter().fold(g.sees(mid, eye), |f, p| f.min(g.sees(mid.lerp(*p, 0.8), eye))))
        };
        // the nearest way round that is (a little too near is better than round); it changes its mind only for a better one
        let ways = (0..39).map(|i| s.turn + ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.16 } else { -0.16 });
        // (from the other side they look as good, from behind one of them they do not)
        let cost = |t: &f32| {
            let off = (t - s.turn).abs();
            if let Some(others) = &s.alone {
                let to = out(*t);
                let before = |p: &&Vec2| (**p - mid).dot(to) > 0. && (**p - mid).perp_dot(to).abs() < 0.7;
                return (0.8 - free(*t)).max(0.) * 12. + off * 2. + others.iter().filter(before).count() as f32 * 3.;
            }
            (0.8 - free(*t)).max(0.) * 8.
                + off.min(PI - off).abs() * 0.5
                + (t - self.turn).abs() * 0.4
                + 4. * t.sin().powi(4)
        };
        let goal = ways.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap_or(s.turn);
        // (it does not squeeze past somebody's back on its way round: it cuts)
        let eye = Vec2::new(self.eye.x, self.eye.z);
        if (goal - self.turn).abs() > 0.5 && s.at.iter().any(|p| p.distance(eye) < 1.3) {
            self.set = false;
        }
        self.turn = if self.set { self.turn + ((goal - self.turn) * 0.08).clamp(-0.05, 0.05) } else { goal };
        let away = out(self.turn);
        let wall = ground.map_or(1., |g| g.sees(mid, mid + away * (d + CLEAR)));
        let full = d;
        let d = ((d + CLEAR) * wall - CLEAR).max(1.6);
        let eye = mid + away * d;
        // (from too near it looks down on them)
        let up = s.floor + HIGH + s.high + (d - 5.).max(0.) * 0.25 + (full - d) * 0.4;
        let eye = Vec3::new(eye.x, up.max(ground.map_or(0., |g| g.height(eye)) + 0.35), eye.y);
        // (the highest is in the picture, unless it is too near for both that and the lowest)
        let half = eye.distance(Vec3::new(mid.x, eye.y, mid.y)) * (FOV * 0.5).tan();
        let most = if s.alone.is_some() { s.top } else { (s.low + s.top) * 0.5 };
        let looks = (HIGH + 0.6 * rise).max((s.top - half * 0.9).min(most));
        let target = Vec3::new(mid.x, s.floor + looks, mid.y);
        let eye = eye + Vec3::Y * (looks - HIGH - 0.6 * rise) * 0.5;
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
    /// Over the shoulder of the one above, who stands on `floor` and goes `way`, at who falls (0x22F20). As long as the
    /// floor hides them (`out` 0, 1: past its edge) it looks where they went.
    pub fn over(&mut self, above: Vec3, floor: f32, way: Vec2, falls: Vec3, out: f32, ground: Option<&Ground>) {
        let from = Vec2::new(above.x, above.z);
        let back = way * (-1.4 - out) + way.perp() * 0.7;
        let free = ground.filter(|_| out == 0.).map_or(1., |g| g.free(from, from + back * 1.2) * 1.2 - 0.2);
        let eye = from + back * free.clamp(0.1, 1.);
        let eye = Vec3::new(eye.x, above.y + 1.5 + 1.3 * out, eye.y);
        let edge = Vec3::new(falls.x, falls.y.max(floor + 0.2), falls.z);
        let target = edge.lerp(falls, out * out * (3. - 2. * out));
        let part = if self.set { 0.25 } else { 1. };
        self.eye += (eye - self.eye) * part;
        self.target += (target - self.target) * part;
        (self.turn, self.set) = (0., true);
    }
    /// Tick `t` of the fall down the tower: from below at its window, then down along the sign, and along the street.
    pub fn below(&mut self, t: u16) {
        let i = TOWER.partition_point(|k| k.0 <= t).clamp(1, TOWER.len() - 1);
        let ((from, a), (to, b)) = (TOWER[i - 1], TOWER[i]);
        let part = (f32::from(t - from) / f32::from(to - from)).min(1.);
        let [x, y, z, round, up]: [f32; 5] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part);
        self.eye = Vec3::new(x, y, z);
        self.target = self.eye + Vec3::new(-round.cos() * up.cos(), up.sin(), -round.sin() * up.cos()) * 10.;
        (self.fov, self.turn, self.set) = (FOV, 0., true);
    }
    /// Whether it has come to the other side of the two: from now on it counts from there, on the line turned round.
    pub fn swap(&mut self) -> bool {
        let over = self.turn.abs() > FRAC_PI_2 + 0.15;
        if over {
            self.turn -= PI.copysign(self.turn);
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_is_seen_from_beside_them() {
        // (they turn round each other in it)
        let pairs: Vec<_> = (0..12).map(|i| [0., PI].map(|a| Vec2::from_angle(a + i as f32 * 0.1) * 0.5)).collect();
        let mut c = Camera::default();
        c.beside(&pairs, 1.5, 0.8, 0., Vec2::X, None);
        let eye = Vec2::new(c.eye.x, c.eye.z);
        assert!(pairs.iter().all(|[a, b]| (*a - eye).angle_to(*b - eye).abs() > 0.15), "{eye}");
    }

    #[test]
    fn both_are_in_the_picture() {
        let shot = |gap: f32| Shot {
            mid: Vec2::ZERO,
            alone: None,
            at: vec![Vec2::new(-gap / 2., 0.), Vec2::new(gap / 2., 0.)],
            line: Vec2::X,
            floor: 2.,
            low: 0.,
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
        // one thrown high up is in it, and so is one it cannot get away from
        c.follow(&Shot { top: 4., ..shot(1.2) }, None);
        for _ in 0..200 {
            c.follow(&Shot { top: 4., ..shot(1.2) }, None);
        }
        let high = |c: &Camera, y: f32| {
            let (look, to) = ((c.target - c.eye).normalize(), (Vec3::new(0., y, 0.) - c.eye).normalize());
            look.angle_between(to)
        };
        assert!(high(&c, 5.9) < FOV / 2., "{} {}", c.eye, c.target);
        c.cut();
        for _ in 0..200 {
            c.follow(&shot(4.6), None);
        }
        // half the picture at 16:9 is wider than half the gap
        assert!((c.eye.z * (FOV / 2.).tan() * 16. / 9.) > 2.3 + 0.5);
    }

    #[test]
    fn a_winner_is_seen_from_the_front_past_a_partner() {
        let shot = |others: Vec<Vec2>| Shot {
            at: vec![Vec2::ZERO],
            mid: Vec2::ZERO,
            alone: Some(others),
            line: Vec2::X,
            floor: 0.,
            low: 0.,
            top: 1.7,
            turn: 0.35,
            zoom: 0.75,
            high: 0.,
        };
        let eye = |others| {
            let mut c = Camera { turn: 3., ..Default::default() };
            c.follow(&shot(others), None);
            Vec2::new(c.eye.x, c.eye.z).normalize()
        };
        let front = Vec2::from_angle(0.35).rotate(Vec2::Y);
        assert!(eye(vec![]).dot(front) > 0.99 && eye(vec![front * -1.]).dot(front) > 0.99);
        let past = eye(vec![front]);
        assert!(past.perp_dot(front).abs() >= 0.7 && past.dot(front) > 0.5, "{past}");
    }
}
