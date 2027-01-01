//! What hangs from a fighter's bones: hair, sashes and ribbons (chains, 0x42540), skirts and coats (grids, 0x403F0),
//! wide sleeves (rings around a limb, 0x430F0), and the rings of the knees, elbows and shoulders (0x4F5B8). The game's
//! own solver with the models' numbers, one step a tick. It belongs to the picture: no fight depends on it.
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use serde::Deserialize;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

/// More of these at once and everything hangs anew.
const MOST: u32 = 8;
/// How much of a tick's way the clothes feel at least, in a long fall too, and at most.
const WIND: [f32; 2] = [0.04, 0.25];
const BONES: usize = 17;

#[derive(Default, Deserialize)]
pub struct Garments {
    #[serde(default)]
    chains: Vec<Chain>,
    #[serde(default)]
    cloths: Vec<Cloth>,
    #[serde(default)]
    seams: Vec<Seam>,
    /// Where each joint is in the bind pose, on the one above it.
    #[serde(skip)]
    rest: Vec<Vec3>,
    #[serde(skip)]
    last: Option<(u32, Vec3)>,
}
#[derive(Deserialize)]
struct Shape {
    bone: usize,
    kind: u8,
    p: [f32; 6],
}
#[derive(Deserialize)]
struct Chain {
    mode: u8,
    seg: f32,
    pull: Vec3,
    decay: f32,
    stiffness: f32,
    shapes: Vec<Shape>,
    first: usize,
    joint: usize,
    attach: Vec3,
    nodes: usize,
    ends: bool,
    #[serde(flatten)]
    how: How,
    #[serde(skip)]
    state: Vec<Node>,
}
#[derive(Deserialize)]
struct How {
    gravity: f32,
    inertia: f32,
    damping: f32,
    cap: f32,
}
#[derive(Clone, Copy, Default)]
struct Node {
    pos: Vec3,
    seg: Vec3,
    vel: Vec3,
    was: Vec3,
}
#[derive(Deserialize)]
struct Cloth {
    shapes: Vec<Shape>,
    first: usize,
    joint: usize,
    #[serde(flatten)]
    how: How,
    #[serde(flatten)]
    form: Form,
    #[serde(skip)]
    state: Vec<Node>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Form {
    Grid(Grid),
    Sleeve(Sleeve),
}
#[derive(Deserialize)]
struct Grid {
    cols: usize,
    rows: usize,
    closed: bool,
    flags: u8,
    lengths: Vec<f32>,
    widths: Vec<f32>,
    half: usize,
    decay: f32,
    stiffness: f32,
    anchors: Vec<Vec3>,
    angles: Vec<f32>,
    pull: Vec<Vec3>,
    fit: Option<Fit>,
}
#[derive(Deserialize)]
struct Fit {
    axis: u32,
    centre: Vec2,
    spread: f32,
    near: f32,
    far: f32,
    from: (usize, Vec3),
    to: (usize, Vec3),
    start: f32,
    end: f32,
    step: f32,
    spring: f32,
}
#[derive(Deserialize)]
struct Sleeve {
    rings: Vec<usize>,
    steps: Vec<f32>,
    widths: Vec<f32>,
    kept: Vec<u8>,
    top: Vec<Vec3>,
    start: Vec3,
    limb: Option<Limb>,
    centre: Vec2,
    spread: f32,
    near: f32,
    far: f32,
}
#[derive(Deserialize)]
struct Limb {
    from: (usize, Vec3),
    to: (usize, Vec3),
    then: Option<(usize, Vec3)>,
    bend: [f32; 2],
    turn: [f32; 4],
}
#[derive(Deserialize)]
struct Seam {
    first: usize,
    from: usize,
    to: usize,
    curve: [Vec3; 10],
    along: Vec<f32>,
}

/// `a` made `l` long.
fn long(a: Vec3, l: f32) -> Vec3 {
    let n = a.length();
    if n > 0. { a * (l / n) } else { a }
}
fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}
fn into(e: &Mat4, p: Vec3) -> Vec3 {
    e.inverse().transform_point3(p)
}
/// How far to move a point at `d` from a shape's middle for it to lie on its surface.
fn push(d: Vec3, r: f32, inside: bool) -> Option<Vec3> {
    let l = d.length();
    (l != 0. && if inside { l > r } else { l < r }).then(|| d * ((r - l) / l))
}
fn beyond(x: f32, a: f32, b: f32) -> f32 {
    if x > b {
        x - b
    } else if x < a {
        x - a
    } else {
        0.
    }
}
/// A capsule along an axis: the two other axes its middle is given in, then its own.
fn around(axis: u32) -> [usize; 3] {
    [[2, 1, 0], [0, 2, 1], [0, 1, 2]][axis.min(2) as usize]
}
fn cone(z: f32, q: &[f32; 6]) -> (f32, f32) {
    if z > q[5] {
        (q[3], z - q[5])
    } else if z < q[4] {
        (q[2], z - q[4])
    } else {
        ((q[3] - q[2]) * (z - q[4]) / (q[5] - q[4]) + q[2], 0.)
    }
}

impl Shape {
    /// The move that takes a point out of it (kinds 0 to 7: 0x3A1B0 ..).
    fn out(&self, p: Vec3) -> Option<Vec3> {
        let q = &self.p;
        let (mid, size) = (Vec3::new(q[0], q[1], q[2]), Vec3::new(q[3], q[4], q[5]));
        match self.kind {
            0 => {
                let gaps = [p.x - q[0], q[1] - p.x, p.y - q[2], q[3] - p.y, p.z - q[4], q[5] - p.z];
                let (i, gap) = gaps.into_iter().enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
                (gap >= 0.).then(|| Vec3::AXES[i / 2] * if i % 2 == 1 { gap } else { -gap })
            }
            1 => {
                let r = (q[5] - q[4]) / 2.;
                if (0..3).any(|i| p[i] <= q[2 * i] || p[i] >= q[2 * i + 1]) {
                    return None;
                }
                let flat = |x: f32, a: f32, b: f32| beyond(x, a + r, b - r);
                push(Vec3::new(flat(p.x, q[0], q[1]), flat(p.y, q[2], q[3]), p.z - q[4] - r), r, false)
            }
            2 | 6 => {
                let [u, v, w] = around(q[0] as u32);
                let mut d = Vec3::ZERO;
                (d[u], d[v], d[w]) = (p[u] - q[1], p[v] - q[2], beyond(p[w], q[4], q[5]));
                push(d, q[3], self.kind == 6)
            }
            3 => push(p - mid, q[3], false),
            4 => push((p - mid) / size, 1., false).map(|m| m * size),
            5 => Some(Vec3::from_array([0, 1, 2].map(|i| p[i].max(q[2 * i]).min(q[2 * i + 1]) - p[i]))),
            7 => {
                let (r, z) = cone(p.z, q);
                push(Vec3::new(p.x - q[0], p.y - q[1], z), r, false)
            }
            _ => None,
        }
    }
    /// The same for an edge between two points, both moved alike (0x3B0F0 ..).
    fn edge(&self, a: Vec3, b: Vec3) -> Option<Vec3> {
        let q = &self.p;
        let (mid, size) = (Vec3::new(q[0], q[1], q[2]), Vec3::new(q[3], q[4], q[5]));
        // how far along `d` one is nearest to the middle, from `e`
        let near = |d: Vec3, e: Vec3| {
            let n = d.length_squared();
            (n > 0.).then(|| (-d.dot(e) / n).clamp(0., 1.))
        };
        let d = b - a;
        match self.kind {
            2 => {
                let [u, v, w] = around(q[0] as u32);
                let (mut e, mut f) = (Vec3::ZERO, Vec3::ZERO);
                (e[u], e[v], f[u], f[v]) = (a[u] - q[1], a[v] - q[2], d[u], d[v]);
                let t = near(f, e)?;
                let mut m = e + f * t;
                m[w] = beyond(a[w] + d[w] * t, q[4], q[5]);
                push(m, q[3], false)
            }
            3 => push(a - mid + d * near(d, a - mid)?, q[3], false),
            4 => {
                let (e, f) = ((a - mid) / size, d / size);
                push(e + f * near(f, e)?, 1., false).map(|m| m * size)
            }
            7 => {
                let (e, f) = (Vec3::new(a.x - q[0], a.y - q[1], 0.), Vec3::new(d.x, d.y, 0.));
                let t = near(f, e)?;
                let (r, z) = cone(a.z + d.z * t, q);
                push(e + f * t + Vec3::Z * z, r, false)
            }
            _ => None,
        }
    }
    fn on(&self, world: &[Mat4], joint: usize) -> Mat4 {
        world[if self.bone == 255 { joint } else { self.bone }]
    }
}

/// A segment from `p` kept above the ground (0x39FE0).
fn above(p: Vec3, s: Vec3, ground: f32, l: f32) -> Vec3 {
    if p.y + s.y >= ground {
        return s;
    }
    let up = ground - p.y;
    if up > l {
        return Vec3::Y * l;
    }
    let flat = Vec3::new(s.x, 0., s.z).normalize_or(Vec3::X) * (l * l - up * up).max(0.).sqrt();
    Vec3::new(flat.x, up, flat.z)
}
/// A segment kept out of the shapes, its length kept (0x3D7A0).
fn collide(shapes: &[Shape], world: &[Mat4], joint: usize, p: Vec3, s: Vec3, l: f32) -> Vec3 {
    let (mut tip, mut hit) = (p + s, false);
    for shape in shapes {
        let e = shape.on(world, joint);
        if let Some(m) = shape.out(into(&e, tip)) {
            tip += e.transform_vector3(m);
            hit = true;
        }
    }
    if hit { long(tip - p, l) } else { s }
}
/// The edges between neighbours kept out of the shapes (0x3DA20).
fn edges(shapes: &[Shape], world: &[Mat4], joint: usize, tips: &mut [Vec3], closed: bool) {
    let n = tips.len();
    for shape in shapes {
        let e = shape.on(world, joint);
        let back = e.inverse();
        let mut p: Vec<_> = tips.iter().map(|t| back.transform_point3(*t)).collect();
        for b in usize::from(!closed)..n {
            let a = (b + n - 1) % n;
            if let Some(m) = shape.edge(p[a], p[b]) {
                for i in [a, b] {
                    p[i] += m;
                    tips[i] += e.transform_vector3(m);
                }
            }
        }
    }
}

impl Node {
    fn hang(pos: Vec3, seg: Vec3) -> Self {
        Self { pos, seg, ..Self::default() }
    }
    /// One step of one that hangs from `p`: `carry` pulls it, `stiff` takes it toward the direction of `lead`.
    fn step(&mut self, how: &How, p: Vec3, carry: Vec3, lead: Vec3, stiff: f32, l: f32) -> Vec3 {
        let d = self.pos - p;
        self.vel = (self.vel + d - self.was) * how.damping;
        self.was = d;
        self.vel.y -= how.gravity / 2.;
        let by = carry + d * how.inertia + self.vel + (lead - self.seg) * stiff;
        long(self.seg + by.clamp_length_max(how.cap), l)
    }
}

impl Chain {
    fn step(&mut self, world: &mut [Mat4], floor: f32) {
        let e = world[self.joint];
        let start = e.transform_point3(self.attach);
        let (mut p, mut carry, mut lead) = (start, e.transform_vector3(self.pull), None);
        for n in &mut self.state {
            let now = carry;
            carry *= self.decay;
            let s = n.step(&self.how, p, now, lead.unwrap_or(carry), self.stiffness, self.seg);
            let s = above(p, collide(&self.shapes, world, self.joint, p, s, self.seg), floor + 0.003, self.seg);
            (n.pos, n.seg, lead) = (p, s, Some(s));
            p += s;
        }
        // the nodes' frames, turned in the bone's space (0x3F5F0, 0x3AA20)
        let back = e.inverse();
        let mut p = start;
        for (i, n) in self.state.iter().enumerate() {
            let s = n.seg;
            if self.ends {
                p += s;
            }
            let next = self.state.get(i + 1).filter(|_| self.ends).map_or(Vec3::ZERO, |n| n.seg);
            let d = back.transform_vector3(s + next);
            let turn = if self.mode == 3 {
                Quat::from_rotation_y(d.x.atan2(d.z) - FRAC_PI_2)
                    * Quat::from_rotation_z(d.y.atan2(d.x.hypot(d.z)) + FRAC_PI_2)
            } else {
                Quat::from_rotation_x(d.z.atan2(d.y) + PI) * Quat::from_rotation_z(d.x.atan2(d.y.hypot(d.z)))
            };
            world[self.first + i] = e * Mat4::from_rotation_translation(turn, back.transform_point3(p));
            if !self.ends {
                p += s;
            }
        }
    }
}

impl Fit {
    /// A cloth around a limb: bent with the part below (`angle`) about y, and kept within a range around it (0x3CCB0).
    fn fit(&self, mut z: f32, angle: f32, at: f32, p: Vec3, s: Vec3) -> (f32, Vec3) {
        let (mut bend, mut m) = (0., 0.);
        if z.abs() > self.start {
            m = z.abs().min(self.end) * if self.step < 0. { -1. } else { 1. };
            bend = if z.abs() < self.end { angle * (z.abs() - self.start) / (self.end - self.start) } else { angle };
        }
        let turn = |v: Vec3, a: f32, m: f32| {
            let (n, c) = a.sin_cos();
            let z = v.z - m;
            Vec3::new(c * v.x - n * z, v.y, c * z + n * v.x + m)
        };
        let (p, mut s) = (turn(p, bend, m), turn(s, bend, 0.));
        let least = z + self.step;
        z += s.z;
        if if self.step >= 0. { least > z } else { least < z } {
            s.z += least - z;
            z = least;
        }
        let [u, v, _] = around(self.axis);
        let (a, b) = (p[u] + s[u] - self.centre.x, p[v] + s[v] - self.centre.y);
        let r = a.hypot(b);
        if r > 0. {
            let at = at + wrap(b.atan2(a) - at).clamp(-self.spread, self.spread);
            let to = r.max(self.near).min(self.far);
            s[u] = to * at.cos() - p[u] + self.centre.x;
            s[v] = to * at.sin() - p[v] + self.centre.y;
        }
        (z, turn(s, -bend, 0.))
    }
}

impl Grid {
    fn step(&self, c: &mut ClothState, world: &mut [Mat4], floor: f32) {
        let e = world[c.joint];
        let back = e.inverse();
        let (cols, rows) = (self.cols, self.rows);
        let mut base: Vec<_> = self.anchors.iter().map(|a| e.transform_point3(*a)).collect();
        let mut carry: Vec<_> = self.pull.iter().map(|a| e.transform_vector3(*a)).collect();
        let mut stiff = vec![self.stiffness; cols];
        let mut z: Vec<_> = self.anchors.iter().map(|a| a.z).collect();
        let mut angle = 0.;
        if let Some(f) = &self.fit {
            let [to, from] = [f.to, f.from].map(|(b, at)| world[b].transform_point3(at));
            let d = back.transform_vector3(to - from);
            angle = wrap(d.x.atan2(d.z) + if f.step < 0. { PI } else { 0. });
            let a = if f.step < 0. { wrap(angle + PI) } else { angle };
            for (s, p) in stiff.iter_mut().zip(&self.anchors) {
                if if a < 0. { p.x < 0. } else { p.x > 0. } {
                    *s -= a.clamp(-FRAC_PI_3, FRAC_PI_3).tan() * f.spring * p.x;
                }
            }
        }
        for r in 0..rows {
            // (flag 2: a closed belt, open below it)
            let belt = self.flags & 2 != 0 && r == 0;
            let n = if belt { cols - 1 } else { cols };
            let closed = belt || self.closed;
            let width = self.widths[r];
            let mut segs = Vec::with_capacity(n);
            for i in 0..n {
                let (now, l) = (carry[i], self.lengths[i]);
                carry[i] = now * self.decay;
                let lead = if r > 0 { c.state[i * rows + r - 1].seg } else { carry[i] };
                let s = c.state[i * rows + r].step(c.how, base[i], now, lead, stiff[i], l);
                segs.push(above(base[i], s, floor + 0.002 - 0.001 * r as f32, l));
            }
            // neighbours no further apart than the cloth is wide (0x39DD0)
            let mut hold = |a: usize, b: usize| {
                let d = base[b] + segs[b] - base[a] - segs[a];
                let l = d.length();
                if self.flags & 0x10 != 0 || l > width {
                    let m = d * ((l - width) / 2. / if l > 0. { l } else { 1. });
                    segs[b] -= m;
                    segs[a] += m;
                }
            };
            if closed {
                (0..n).for_each(|i| hold((i + n - 1) % n, i));
            } else {
                (0..self.half.min(n - 1)).for_each(|i| hold(i, i + 1));
                (self.half + 1..n).rev().for_each(|i| hold(i, i - 1));
            }
            if let Some(f) = &self.fit {
                for i in 0..n {
                    let (p, s) = (back.transform_point3(base[i]), back.transform_vector3(segs[i]));
                    let (to, s) = f.fit(z[i], angle, self.angles[i], p, s);
                    z[i] = to;
                    segs[i] = e.transform_vector3(s);
                }
            }
            if !closed && self.flags & 4 != 0 {
                for i in [0, n - 1] {
                    segs[i] = collide(c.shapes, world, c.joint, base[i], segs[i], self.lengths[n - 1]);
                }
            }
            let mut tips: Vec<_> = segs.iter().zip(&base).map(|(s, b)| *b + *s).collect();
            edges(c.shapes, world, c.joint, &mut tips, closed);
            for i in 0..cols {
                let from = if i < n { i } else { 0 };
                let s = &mut c.state[i * rows + r];
                (s.pos, s.seg) = (base[from], tips[from] - base[from]);
            }
            for i in 0..cols {
                let s = &c.state[i * rows + r];
                base[i] = s.pos + s.seg;
            }
        }
        self.place(c, world);
    }

    /// The nodes onto the grid (0x3F890, 0x3FA50).
    fn place(&self, c: &ClothState, world: &mut [Mat4]) {
        let (cols, rows) = (self.cols, self.rows);
        let e = world[c.joint];
        let back = e.inverse();
        let now: Vec<_> = c.state.iter().map(|s| back.transform_point3(s.pos + s.seg)).collect();
        // the cloth's frame at a node: down its column and across to its neighbours
        let frame = |p: &[Vec3], i: usize, r: usize| {
            let (a, b) = if self.closed {
                ((i + cols - 1) % cols, (i + 1) % cols)
            } else {
                (i.saturating_sub(1), (i + 1).min(cols - 1))
            };
            let d = long(p[i * rows + r] - if r > 0 { p[i * rows + r - 1] } else { self.anchors[i] }, 1.);
            let n = long((p[b * rows + r] - p[a * rows + r]).cross(d), 1.);
            (n.length() > 0.5).then(|| Mat3::from_cols(d.cross(n), d, n))
        };
        // (vertices beside their nodes: a row turns as one, about y)
        let at = |i: &usize| self.anchors[*i].x;
        let left = (0..cols).min_by(|a, b| at(a).total_cmp(&at(b))).unwrap_or(0);
        let right = (0..cols).rev().max_by(|a, b| at(a).total_cmp(&at(b))).unwrap_or(0);
        for i in 0..cols {
            for r in 0..rows {
                let turn = if self.flags & 0x80 != 0 {
                    let d = now[right * rows + r] - now[left * rows + r];
                    Quat::from_rotation_y(if self.fit.is_some() { (-d.z).atan2(d.x) } else { 0. })
                } else if let (Some(a), Some(b)) = (frame(&now, i, r), frame(c.rest, i, r)) {
                    Quat::from_mat3(&(a * b.transpose()))
                } else {
                    Quat::IDENTITY
                };
                world[c.first + i * rows + r] = e * Mat4::from_rotation_translation(turn, now[i * rows + r]);
            }
        }
        if self.flags & 0xc0 == 0x40 {
            for i in 0..cols {
                let a = now[i * rows + rows - 1];
                let o = now[(i + cols / 2) % cols * rows + rows - 1];
                let mut m = world[c.first + i * rows + rows - 1];
                m.w_axis = e.transform_point3(a + long(o - a, 0.005)).extend(1.);
                world[c.first + cols * rows + i] = m;
            }
        }
    }
}

/// What a cloth of either form works on.
struct ClothState<'a> {
    how: &'a How,
    shapes: &'a [Shape],
    joint: usize,
    first: usize,
    rest: &'a [Vec3],
    state: &'a mut [Node],
}

impl Sleeve {
    /// Each ring lies in its own plane, hangs from the one above and stays around the limb (0x418E0).
    /// shortcut: the limb pushes a ring as a whole (0x44620 lets it slide round the limb), when a sleeve folds wrongly
    fn step(&self, c: &mut ClothState, world: &mut [Mat4]) {
        let e = world[c.joint];
        let inverse = e.inverse();
        let back = if self.steps[0] < 0. { -1. } else { 1. };
        let mut angles = [0.; 2];
        if let Some(l) = &self.limb {
            let at = |(b, p): (usize, Vec3)| world[b].transform_point3(p);
            let angle = |a, b| {
                let d = inverse.transform_vector3(at(b) - at(a));
                (back * d.x).atan2(back * d.z)
            };
            angles = [angle(l.from, l.to); 2];
            if let Some(t) = l.then {
                angles[1] = angle(l.to, t);
            }
        }
        let [a1, a2] = angles;
        let along = |p: Vec3, a: f32, l: f32| p + Vec3::new(a.sin(), 0., a.cos()) * l * back;
        let n = self.top.len();
        let mut above: Vec<_> = self.top.iter().map(|p| e.transform_point3(*p)).collect();
        let (mut z, mut k) = (self.start.z, 0);
        for (r, &count) in self.rings.iter().enumerate() {
            z += self.steps[r];
            let s = z.abs();
            let (mut o, mut turn) = (Vec3::new(self.start.x, self.start.y, z), 0.);
            if let Some(l) = &self.limb {
                let ([b1, b2], [t0, t1, t2, t3]) = (l.bend, l.turn);
                let knee = Vec3::new(self.start.x, self.start.y, back * b1);
                let one = l.then.is_none();
                if s >= b1 {
                    o = if one || s < b1 + b2 {
                        along(knee, a1, s - b1)
                    } else {
                        along(along(knee, a1, b2), a2, s - b1 - b2)
                    };
                }
                turn = if s < t0 {
                    0.
                } else if s < t1 {
                    a1 * (s - t0) / (t1 - t0)
                } else if one || s < t2 {
                    a1
                } else if s < t3 {
                    a1 + wrap(a2 - a1) * (s - t2) / (t3 - t2)
                } else {
                    a2
                };
            }
            // the ring's plane, in the bone's space
            let (sin, cos) = turn.sin_cos();
            let to = |p: Vec3| {
                let q = inverse.transform_point3(p) - o;
                Vec2::new(cos * q.x - sin * q.z, q.y)
            };
            let more = count / n;
            let width = self.widths[r] * if more > 1 { more as f32 - 0.5 } else { 1. };
            let nodes = &mut c.state[k..k + n];
            let mut p: Vec<Vec3> = nodes
                .iter_mut()
                .zip(&above)
                .map(|(m, up)| {
                    let d = m.pos - (*up + m.seg);
                    m.vel = (m.vel + d - m.was) * c.how.damping;
                    m.was = d;
                    m.vel.y -= c.how.gravity;
                    let by = (d * c.how.inertia + m.vel).clamp_length_max(c.how.cap);
                    *up + long(m.seg + by, self.steps[r].abs())
                })
                .collect();
            // neighbours no further apart than the cloth is wide, half way round either way
            let mut hold = |a: usize, b: usize| {
                let d = p[b] - p[a];
                let l = d.length();
                if l > width {
                    p[b] = p[a] + d * (width / l);
                }
            };
            (0..=n / 2).for_each(|i| hold(i % n, (i + 1) % n));
            (0..=n / 2).for_each(|i| hold((n - i) % n, n - 1 - i));
            let mut q: Vec<Vec2> = p.iter().map(|p| to(*p)).collect();
            if self.kept[r] == 0 {
                for (v, top) in q.iter_mut().zip(&self.top) {
                    let (t, d) = (top.truncate() - self.centre, *v - self.centre);
                    let at = t.y.atan2(t.x);
                    let a = at + wrap(d.y.atan2(d.x) - at).clamp(-self.spread, self.spread);
                    *v = self.centre + Vec2::from_angle(a) * d.length().max(self.near).min(self.far);
                }
            } else {
                // a loose ring sags as one, its points no further from its outline than the limb is thick: it cannot
                // fold over
                let rest: Vec<_> = self.top.iter().map(|t| t.truncate() - self.start.truncate()).collect();
                let sag = q.iter().zip(&rest).map(|(v, r)| *v - *r).sum::<Vec2>() / n as f32;
                for (v, r) in q.iter_mut().zip(&rest) {
                    *v = *r + sag + (*v - *r - sag).clamp_length_max(self.near / 2.);
                }
                let area: f32 = (0..n).map(|i| q[i].perp_dot(q[(i + 1) % n])).sum();
                let side = if area < 0. { -1. } else { 1. };
                let (mut worst, mut by) = (0., Vec2::ZERO);
                for i in 0..n {
                    let d = q[(i + 1) % n] - q[i];
                    let out = -d.perp().normalize_or_zero() * side;
                    let gap = self.near - q[i].dot(out);
                    if out != Vec2::ZERO && gap > worst {
                        (worst, by) = (gap, out * gap);
                    }
                }
                q.iter_mut().for_each(|v| *v += by);
            }
            for (p, q) in p.iter_mut().zip(&q) {
                *p = e.transform_point3(o + Vec3::new(cos * q.x, q.y, -sin * q.x));
            }
            edges(c.shapes, world, c.joint, &mut p, true);
            for ((m, p), up) in nodes.iter_mut().zip(&p).zip(&above) {
                (m.pos, m.seg) = (*p, *p - *up);
            }
            above = p;
            // (a finer ring: the points between lie on a curve through these)
            let l: Vec<_> = above.iter().map(|p| inverse.transform_point3(*p)).collect();
            for i in 0..count {
                let (j, t) = (i / more, (i % more) as f32 / more as f32);
                let g = |m: usize| l[(j + n + m - 1) % n];
                let (t2, t3) = (t * t, t * t * t);
                let at = g(0) * (-t / 2. + t2 - t3 / 2.)
                    + g(1) * (1. - 2.5 * t2 + 1.5 * t3)
                    + g(2) * (t / 2. + 2. * t2 - 1.5 * t3)
                    + g(3) * ((t3 - t2) / 2.);
                world[c.first + k + i] = e * Mat4::from_rotation_translation(Quat::from_rotation_y(turn), at);
            }
            k += count;
        }
    }
}

impl Seam {
    /// The rings of vertices between two bones sit on a curve from one to the other.
    fn place(&self, world: &mut [Mat4]) {
        let c = &self.curve;
        let e = world[self.from].inverse() * world[self.to];
        let axis = |i: usize| {
            let (a, b) = (c[i], e.transform_vector3(c[i + 1]));
            [a, b, long(a + b, 1.)]
        };
        let ways = [axis(0), axis(2), axis(4)];
        let places = [c[6], e.transform_point3(c[7]), (e.transform_point3(c[8]) + c[9]) * 0.5];
        for (i, w) in self.along.iter().enumerate() {
            let t = w / 16.;
            let mix = [(1. - t) * (1. - 2. * t), t * (2. * t - 1.), 4. * t * (1. - t)];
            let of = |q: &[Vec3; 3]| q[0] * mix[0] + q[1] * mix[1] + q[2] * mix[2];
            let off = |a: Vec3, n: Vec3| a - n * a.dot(n);
            let z = long(of(&ways[2]), 1.);
            let y = long(off(of(&ways[1]), z), 1.);
            let x = long(off(off(of(&ways[0]), z), y), 1.);
            let m = Mat4::from_cols(x.extend(0.), y.extend(0.), z.extend(0.), of(&places).extend(1.));
            world[self.first + i] = world[self.from] * m;
        }
    }
}

impl Garments {
    /// `rest`: where each joint is on the one above it in the bind pose.
    pub fn new(extras: &serde_json::Value, rest: Vec<Vec3>) -> anyhow::Result<Self> {
        let mut g: Self = if extras["chains"].is_array() { Self::deserialize(extras)? } else { Self::default() };
        g.rest = rest;
        let solid = |s: &Shape| s.bone == 255 || s.bone < BONES;
        // one the numbers of which lead outside the skeleton stays still
        let n = g.rest.len();
        g.chains.retain(|c| c.mode != 0 && c.joint < n && c.first + c.nodes <= n);
        g.cloths.retain(|c| {
            c.joint < n
                && match &c.form {
                    Form::Grid(f) => {
                        let nodes = f.cols * f.rows;
                        f.cols > 1
                            && f.rows > 0
                            && c.first + nodes + if f.flags & 0xc0 == 0x40 { f.cols } else { 0 } <= n
                            && [f.lengths.len(), f.anchors.len(), f.angles.len(), f.pull.len()]
                                .iter()
                                .all(|&l| l >= f.cols)
                            && f.widths.len() >= f.rows
                    }
                    Form::Sleeve(f) => {
                        let (r, top) = (f.rings.len(), f.top.len());
                        c.first + f.rings.iter().sum::<usize>() <= n
                            && top > 0
                            && r > 0
                            && f.rings.iter().all(|c| *c >= top && c % top == 0)
                            && [f.steps.len(), f.widths.len(), f.kept.len()].iter().all(|&l| l >= r)
                    }
                }
        });
        g.seams.retain(|s| s.from < n && s.to < n && s.first + s.along.len() <= n);
        g.chains.iter_mut().for_each(|c| {
            c.shapes.retain(solid);
            c.state = vec![Node::default(); c.nodes];
        });
        g.cloths.iter_mut().for_each(|c| {
            c.shapes.retain(solid);
            c.state = vec![
                Node::default();
                match &c.form {
                    Form::Grid(f) => f.cols * f.rows,
                    Form::Sleeve(f) => f.rings.iter().sum(),
                }
            ];
        });
        Ok(g)
    }

    /// Puts the joints beyond the bones where they are at `tick`, above a floor of this height.
    pub fn act(&mut self, world: &mut [Mat4], tick: u32, floor: f32) {
        for s in &self.seams {
            s.place(world);
        }
        let hips = world[2].w_axis.truncate();
        let steps = match self.last {
            Some((t, _)) if tick >= t && tick - t <= MOST => tick - t,
            _ => {
                self.settle(world);
                60
            }
        };
        // (one who is put elsewhere takes them along, and one who falls fast: they would stand straight up)
        let by = self.last.map_or(Vec3::ZERO, |l| hips - l.1);
        let far = by - by.clamp_length_max((WIND[1] - by.length()).max(WIND[0]));
        if steps <= MOST && far != Vec3::ZERO {
            let states =
                self.chains.iter_mut().map(|c| &mut c.state).chain(self.cloths.iter_mut().map(|c| &mut c.state));
            states.flatten().for_each(|n| n.pos += far);
        }
        self.last = Some((tick, hips));
        // (standing still they are placed all the same: the bones may have moved)
        for _ in 0..steps.max(1) {
            self.step(world, floor);
        }
    }

    fn step(&mut self, world: &mut [Mat4], floor: f32) {
        self.chains.iter_mut().for_each(|c| c.step(world, floor));
        for c in &mut self.cloths {
            let rest = &self.rest[c.first..];
            let mut s = ClothState {
                how: &c.how,
                shapes: &c.shapes,
                joint: c.joint,
                first: c.first,
                rest,
                state: &mut c.state,
            };
            match &c.form {
                Form::Grid(f) => f.step(&mut s, world, floor),
                Form::Sleeve(f) => f.step(&mut s, world),
            }
        }
    }

    fn settle(&mut self, world: &[Mat4]) {
        for c in &mut self.chains {
            let mut p = world[c.joint].transform_point3(c.attach);
            for n in &mut c.state {
                *n = Node::hang(p, Vec3::NEG_Y * c.seg);
                p += n.seg;
            }
        }
        for c in &mut self.cloths {
            let e = world[c.joint];
            let rest = |i: usize| e.transform_point3(self.rest[c.first + i]);
            match &c.form {
                Form::Grid(f) => {
                    for i in 0..f.cols {
                        let mut p = e.transform_point3(f.anchors[i]);
                        for (k, n) in c.state.iter_mut().enumerate().skip(i * f.rows).take(f.rows) {
                            *n = Node::hang(p, rest(k) - p);
                            p = rest(k);
                        }
                    }
                }
                Form::Sleeve(f) => {
                    let n = f.top.len();
                    let mut above: Vec<_> = f.top.iter().map(|p| e.transform_point3(*p)).collect();
                    let mut k = 0;
                    for count in &f.rings {
                        for (i, up) in above.iter_mut().enumerate() {
                            let p = rest(k + i * count / n);
                            c.state[k + i] = Node::hang(p, p - *up);
                            *up = p;
                        }
                        k += count;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_fall_does_not_turn_clothes_up() {
        let chain = serde_json::json!({"chains": [{"mode": 1, "seg": 0.1, "gravity": 0.007, "inertia": 0.3,
            "damping": 0.92, "pull": [0., -0.03, 0.], "decay": 0.5, "stiffness": 0., "cap": 0.075, "shapes": [],
            "first": 17, "joint": 2, "attach": [0.31, 0., 0.], "nodes": 4, "ends": true}]});
        let mut g = Garments::new(&chain, vec![Vec3::ZERO; 21]).unwrap();
        for t in 1..60 {
            let mut world = vec![Mat4::from_translation(Vec3::Y * (90. - 0.33 * t as f32)); 21];
            g.act(&mut world, t, 0.);
            assert!(world[20].w_axis.y < world[2].w_axis.y, "{t}");
        }
    }

    #[test]
    fn a_chain_hangs_and_swings() {
        let ball = serde_json::json!({"bone": 2, "kind": 3, "p": [0., 0., 0., 0.3, 0., 0.]});
        let chain = serde_json::json!({"chains": [{"mode": 1, "seg": 0.1, "gravity": 0.007, "inertia": 0.3,
            "damping": 0.92, "pull": [0., -0.03, 0.], "decay": 0.5, "stiffness": 0., "cap": 0.075, "shapes": [ball],
            "first": 17, "joint": 2, "attach": [0.31, 0., 0.], "nodes": 4, "ends": true}]});
        let mut g = Garments::new(&chain, vec![Vec3::ZERO; 21]).unwrap();
        let mut world = vec![Mat4::from_translation(Vec3::Y); 21];
        let tip = |w: &[Mat4]| w[20].w_axis.truncate();
        g.act(&mut world, 1, 0.);
        // down beside the ball, all four long
        assert!((tip(&world) - Vec3::new(0.31, 0.6, 0.)).length() < 0.05, "{}", tip(&world));
        for t in 2..12 {
            world[2].w_axis.x += 0.1;
            g.act(&mut world, t, 0.);
        }
        let behind = world[2].w_axis.x + 0.31 - tip(&world).x;
        assert!(behind > 0.1, "{behind}");
        // near the floor it lies on it
        world[2].w_axis.y = 0.1;
        for t in 12..60 {
            g.act(&mut world, t, 0.);
        }
        assert!((17..21).all(|j| world[j].w_axis.y > -0.01));
    }
}
