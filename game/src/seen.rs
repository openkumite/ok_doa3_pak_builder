//! What of an arena is in the picture: the rest is neither moved nor drawn.
use crate::view::Part;
use glam::{Mat3, Mat4, Vec3};
use kumite_sdk::scene::{Scene, Surface, Vertex};

/// The lowest and the highest corner.
pub type Bounds = [Vec3; 2];

/// Around these; none around nothing.
pub fn around(points: impl Iterator<Item = Vec3>) -> Option<Bounds> {
    points.fold(None, |b, p| Some(b.map_or([p; 2], |[low, high]: Bounds| [low.min(p), high.max(p)])))
}

/// `b` where `m` takes it. None: nothing is left of it.
pub fn carried(b: Bounds, m: &Mat4) -> Option<Bounds> {
    let turn = Mat3::from_mat4(*m);
    if turn == Mat3::ZERO {
        return None;
    }
    let (middle, half) = (m.transform_point3((b[0] + b[1]) * 0.5), (b[1] - b[0]) * 0.5);
    let reach = turn.x_axis.abs() * half.x + turn.y_axis.abs() * half.y + turn.z_axis.abs() * half.z;
    Some([middle - reach, middle + reach])
}

/// The sides of the picture, seen from `eye`: they look inwards.
#[derive(Clone, Copy)]
struct Look {
    eye: Vec3,
    sides: [Vec3; 5],
}
impl Look {
    fn new(s: &Scene, aspect: f32) -> Self {
        let (eye, target) = (Vec3::from(s.eye), Vec3::from(s.target));
        let ahead = (target - eye).normalize_or(Vec3::NEG_Z);
        let right = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(ahead);
        // (a little more than there is)
        let high = (s.fov * 0.5).tan() * 1.05;
        let wide = high * aspect;
        let sides = [ahead, right + ahead * wide, ahead * wide - right, up + ahead * high, ahead * high - up];
        Self { eye, sides: sides.map(Vec3::normalize) }
    }
    fn has(&self, [low, high]: Bounds) -> bool {
        self.sides.iter().all(|n| {
            // (the corner farthest in)
            let far = Vec3::select(n.cmpgt(Vec3::ZERO), high, low);
            (far - self.eye).dot(*n) > -0.1
        })
    }
}

/// From where the arena is seen, now and a tick ago: the engine may show what is between.
#[derive(Default)]
pub struct Seen {
    looks: Vec<Look>,
    /// How high the floor is that mirrors.
    mirror: Option<f32>,
}
impl Seen {
    pub fn look(&mut self, s: &Scene, aspect: f32) {
        let now = Look::new(s, aspect);
        let before = self.looks.last().copied();
        // (after a cut everything)
        let near = before.filter(|b| b.eye.distance(now.eye) < 1. && b.sides[0].dot(now.sides[0]) > 0.98);
        self.looks.clear();
        self.looks.extend(near);
        self.looks.push(now);
        self.mirror = s.mirror;
    }
    fn cut(&self) -> bool {
        self.looks.len() < 2
    }
    pub fn has(&self, b: Bounds) -> bool {
        let over = |[low, high]: Bounds, y: f32| {
            [Vec3::new(low.x, 2. * y - high.y, low.z), Vec3::new(high.x, 2. * y - low.y, high.z)]
        };
        self.cut() || self.looks.iter().any(|l| l.has(b) || self.mirror.is_some_and(|y| l.has(over(b, y))))
    }
}

/// A piece is not cut further when it has so few triangles or vertices, or is no longer than this.
const FEW: usize = 200;
const SHORT: f32 = 8.;

/// Sorts `all` into pieces that are close together, each in the order it was in. `at`: where one is; `size`: how much of
/// `FEW` it is.
fn close<T: Copy>(all: Vec<T>, at: &impl Fn(T) -> Vec3, size: &impl Fn(T) -> usize, out: &mut Vec<Vec<T>>) {
    let Some([low, high]) = around(all.iter().map(|&t| at(t))) else { return };
    let long = high - low;
    if all.iter().map(|&t| size(t)).sum::<usize>() <= FEW || long.max_element() <= SHORT {
        out.push(all);
        return;
    }
    let axis = long.max_position();
    let mut places: Vec<f32> = all.iter().map(|&t| at(t)[axis]).collect();
    places.sort_by(f32::total_cmp);
    // (what stands at one place stays together)
    let mut middle = places[places.len() / 2];
    if middle == places[0] {
        middle = (low[axis] + high[axis]) * 0.5;
    }
    let (a, b) = all.into_iter().partition(|&t| at(t)[axis] < middle);
    close(a, at, size, out);
    close(b, at, size, out);
}

/// Cuts a part of an arena into pieces that are seen or not. What is seen through and stays is left whole: its order
/// matters.
pub fn pieces(part: Part) -> Vec<Part> {
    let mut out = vec![];
    if part.thing.is_some() || !part.over.is_empty() {
        out.push(part);
    } else if part.source.is_empty() && part.surface == Surface::Scenery {
        let place = |i: u32| Vec3::from(part.vertices[i as usize].pos);
        let mut sets = vec![];
        // (the engine mirrors on level triangles alone: the others are apart from them, and say so)
        let level = |t: &[u32; 3]| {
            let [a, b, c] = t.map(place);
            let polished = t.iter().any(|&i| part.vertices[i as usize].material[3] > 0.);
            polished && (b - a).cross(c - a).normalize_or(Vec3::Y).y.abs() > 0.95
        };
        let (floor, all): (Vec<_>, Vec<_>) = part.indices.as_chunks::<3>().0.iter().copied().partition(level);
        let middle = |t: [u32; 3]| t.map(place).iter().sum::<Vec3>() / 3.;
        close(floor, &middle, &|_| 1, &mut sets);
        let floors = sets.len();
        close(all, &middle, &|_| 1, &mut sets);
        let mut to = vec![u32::MAX; part.vertices.len()];
        for (n, set) in sets.into_iter().enumerate() {
            let mut vertices: Vec<Vertex> = vec![];
            let mut own = vec![];
            let indices = set.as_flattened().iter().map(|&i| {
                let at = &mut to[i as usize];
                if *at == u32::MAX {
                    *at = vertices.len() as u32;
                    vertices.push(part.vertices[i as usize]);
                    own.push(i as usize);
                }
                *at
            });
            let indices = indices.collect();
            own.into_iter().for_each(|i| to[i] = u32::MAX);
            if n >= floors {
                vertices.iter_mut().for_each(|v| v.material[3] = 0.);
            }
            let mut q = part.like();
            (q.vertices, q.indices) = (vertices, indices);
            out.push(q);
        }
    } else if part.surface == Surface::Scenery && part.moves() && part.skin.is_none() && part.groups.len() > 1 {
        // (what is seen through stays whole: which of two is over the other goes by their order)
        // the nodes in it: from which vertex to which
        let nodes: Vec<(usize, usize)> =
            part.groups.iter().scan(0, |from, g| Some((std::mem::replace(from, g.0), g.0))).collect();
        let middle = |k: usize| {
            let b = around(part.vertices[nodes[k].0..nodes[k].1].iter().map(|v| v.pos.into()));
            b.map_or(Vec3::ZERO, |[low, high]| (low + high) * 0.5)
        };
        let mut sets = vec![];
        close((0..nodes.len()).collect(), &middle, &|k| nodes[k].1 - nodes[k].0, &mut sets);
        let mut to = vec![(0, 0); part.vertices.len()];
        let mut made: Vec<Part> = vec![];
        for (n, set) in sets.into_iter().enumerate() {
            let mut q = part.like();
            for k in set {
                let (from, end) = nodes[k];
                let first = q.vertices.len() as u32;
                to[from..end].iter_mut().zip(first..).for_each(|(t, i)| *t = (n, i));
                q.vertices.extend(&part.vertices[from..end]);
                q.source.extend(&part.source[from..end]);
                q.alpha.extend(part.alpha.get(from..end).into_iter().flatten());
                q.groups.push((q.vertices.len(), part.groups[k].1, part.groups[k].2));
            }
            made.push(q);
        }
        // (a triangle is of one node)
        for t in part.indices.as_chunks::<3>().0 {
            made[to[t[0] as usize].0].indices.extend(t.map(|i| to[i as usize].1));
        }
        out.extend(made);
    } else {
        out.push(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_in_the_picture_is_seen() {
        let mut s = Scene::new([0., 1., 0.], [0., 1., -5.], 0.62);
        let mut seen = Seen::default();
        let cube = |x: f32, y: f32, z: f32| [Vec3::new(x, y, z) - 0.5, Vec3::new(x, y, z) + 0.5];
        seen.look(&s, 1.6);
        assert!(seen.has(cube(0., 1., 9.)), "everything after a cut");
        seen.look(&s, 1.6);
        assert!(
            seen.has(cube(0., 1., -5.))
                && seen.has(cube(2.9, 1., -5.))
                && seen.has([Vec3::splat(-99.), Vec3::splat(99.)])
        );
        for out in [cube(0., 1., 9.), cube(4., 1., -5.), cube(-4., 1., -5.), cube(0., 4., -5.)] {
            assert!(!seen.has(out), "{out:?}");
        }
        // a lamp above the picture shows in the floor
        s.mirror = Some(0.);
        s.target = [0., 0., -5.];
        (0..2).for_each(|_| seen.look(&s, 1.6));
        assert!(seen.has(cube(0., 2.6, -6.)));
        s.mirror = None;
        seen.look(&s, 1.6);
        assert!(!seen.has(cube(0., 2.6, -6.)));
    }

    #[test]
    fn bounds_follow_their_node() {
        let b = [Vec3::ZERO, Vec3::new(2., 1., 1.)];
        let m = Mat4::from_translation(Vec3::X * 5.) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let [low, high] = carried(b, &m).unwrap();
        assert!(low.distance(Vec3::new(5., 0., -2.)) < 1e-4 && high.distance(Vec3::new(6., 1., 0.)) < 1e-4);
        assert!(carried(b, &Mat4::from_scale(Vec3::ZERO)).is_none());
    }

    #[test]
    fn pieces_have_all_triangles_once() {
        let mut out = vec![];
        let at = |i: usize| Vec3::new((i * 37 % 100) as f32, 0., (i % 7) as f32);
        close((0..1000).collect(), &at, &|_| 1, &mut out);
        assert!(out.len() > 3 && out.iter().all(|p| p.is_sorted()));
        let mut all: Vec<usize> = out.into_iter().flatten().collect();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..1000));
        // (many at one place are no endless work)
        let mut out = vec![];
        close((0..1000).collect(), &|i: usize| Vec3::X * if i == 0 { 100. } else { 0. }, &|_| 1, &mut out);
        assert_eq!(out.len(), 2);
    }
}
