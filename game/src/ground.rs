//! The floor and the walls of an arena, and where a fight starts: the disc's own.
use crate::Floor;
use anyhow::{Context, Result, ensure};
use glam::Vec2;

/// How near a wall a fighter's middle gets.
const GAP: f32 = 0.35;
/// The kind of the walls that stop no fighter.
const OPEN: u8 = 254;

pub struct Ground {
    min: Vec2,
    step: f32,
    depth: usize,
    base: f32,
    heights: Vec<u16>,
    walls: Vec<[Vec2; 2]>,
    pub start: Vec2,
    /// From player 1 to player 2.
    pub line: Vec2,
}

/// Where the ways a-b and c-d cross, as a part of a-b.
fn cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<f32> {
    let (u, v, w) = (b - a, d - c, c - a);
    let n = u.perp_dot(v);
    if n.abs() < 1e-9 {
        return None;
    }
    let (s, t) = (w.perp_dot(v) / n, w.perp_dot(u) / n);
    ((0. ..=1.).contains(&s) && (0. ..=1.).contains(&t)).then_some(s)
}

impl Ground {
    pub fn new(f: &Floor, heights: &[u8]) -> Result<Self> {
        let heights: Vec<_> = heights.as_chunks::<2>().0.iter().map(|h| u16::from_le_bytes(*h)).collect();
        ensure!(f.depth > 1 && heights.len() >= 2 * f.depth && f.step > 0., "a broken floor");
        ensure!(heights.len().is_multiple_of(f.depth), "a floor cut short");
        let wall = |w: &(f32, f32, f32, f32, u8)| [Vec2::new(w.0, w.1), Vec2::new(w.2, w.3)];
        Ok(Self {
            min: f.min.into(),
            step: f.step,
            depth: f.depth,
            base: f.base,
            heights,
            walls: f.walls.iter().filter(|w| w.4 != OPEN).map(wall).collect(),
            start: f.start.into(),
            line: Vec2::from_angle(-f.turn * std::f32::consts::TAU),
        })
    }
    pub fn load(f: &Floor) -> Result<Self> {
        Self::new(f, &crate::read(&f.file)?).with_context(|| f.file.clone())
    }
    pub fn height(&self, p: Vec2) -> f32 {
        let q = (p - self.min) / self.step;
        let (rows, deep) = (self.heights.len() / self.depth, self.depth);
        if q.min_element() < 0. || q.x >= (rows - 1) as f32 || q.y >= (deep - 1) as f32 {
            return self.base;
        }
        let (at, f) = (q.floor(), q - q.floor());
        let n = at.x as usize * deep + at.y as usize;
        let h = |k: usize| f32::from(self.heights[n + k] & 0xfff) / 1024.;
        let row = |k: usize| h(k) + (h(k + 1) - h(k)) * f.y;
        self.base + row(0) + (row(deep) - row(0)) * f.x
    }
    /// How far one sees from `a` towards `b`, as a part of the way.
    pub fn free(&self, a: Vec2, b: Vec2) -> f32 {
        self.walls.iter().filter_map(|w| cross(a, b, w[0], w[1])).fold(1., f32::min)
    }
    /// Where one gets who wants to go from `from` to `to`: along the walls, never through one.
    pub fn keep(&self, from: Vec2, to: Vec2) -> Vec2 {
        let mut p = to;
        for _ in 0..3 {
            for [a, b] in &self.walls {
                let along = *b - *a;
                let near = *a + along * ((p - *a).dot(along) / along.length_squared().max(1e-9)).clamp(0., 1.);
                let side = (from - *a).perp_dot(along);
                let through = cross(from, p, *a, *b).is_some();
                if through || p.distance(near) < GAP - 1e-3 {
                    // back to the side one comes from
                    let out = if near == *a || near == *b { p - near } else { along.perp() * -side.signum() };
                    p = near + out.normalize_or(from - near) * GAP;
                }
            }
        }
        if self.free(from, p) < 1. { from } else { p }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_between_and_walls() {
        let f = Floor {
            file: String::new(),
            min: [-4., -4.],
            step: 4.,
            depth: 3,
            base: 1.,
            walls: vec![(-4., 2., 4., 2., 10), (-4., 1., 4., 1., OPEN)],
            start: [0., 0.],
            high: 1.,
            turn: 0.25,
        };
        // 1 m up at the last x
        let g = Ground::new(
            &f,
            &[[0u16; 3], [0; 3], [0x8400; 3]].concat().iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(
            (g.height(Vec2::new(-2., 0.)), g.height(Vec2::new(2., 1.)), g.height(Vec2::new(9., 0.))),
            (1., 1.5, 1.)
        );
        assert!(g.line.distance(Vec2::NEG_Y) < 1e-6);
        // through the open one, along the other, from both sides; a jump far beyond it stays before it
        let from = Vec2::new(0., 0.);
        assert!(g.keep(from, Vec2::new(1., 1.9)).distance(Vec2::new(1., 2. - GAP)) < 1e-3);
        assert!(g.keep(from, Vec2::new(1., 5.)).y < 2.);
        assert!(g.keep(Vec2::new(0., 3.), Vec2::new(1., 2.1)).distance(Vec2::new(1., 2. + GAP)) < 1e-3);
        assert_eq!(g.free(from, Vec2::new(0., 4.)), 0.5);
    }
}
