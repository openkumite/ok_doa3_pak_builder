//! The floor and the walls of an arena, and where a fight starts: the disc's own.
use crate::{Blind, Floor};
use anyhow::{Context, Result, ensure};
use glam::Vec2;
use serde::Deserialize;

/// How near a wall a fighter's middle gets.
const GAP: f32 = 0.35;
/// Walls of the kinds below this and of that one stop no fighter.
const FIRST: u8 = 8;
const OPEN: u8 = 254;
/// What the kinds are for one who is thrown at them: an edge (where there is something below), a wall that hurts.
/// The rest only stops.
const EDGES: [u8; 4] = [12, 13, 14, 24];
const HARD: [u8; 9] = [10, 11, 12, 13, 16, 17, 20, 21, 24];
/// Water on the floor.
const WATER: u16 = 6;

pub struct Ground {
    min: Vec2,
    step: f32,
    depth: usize,
    base: f32,
    heights: Vec<u16>,
    walls: Vec<([Vec2; 2], u8)>,
    pub start: Vec2,
    /// From player 1 to player 2.
    pub line: Vec2,
    /// Where one lands who goes over its edges, and what that takes.
    pub falls: Option<Falls>,
    /// So many ticks take one life here (0: none).
    pub drain: u32,
    /// What hides the fighters from the camera, though it stops nobody.
    pub blind: Option<(Blind, Vec<u8>)>,
}
#[derive(Clone, Deserialize)]
pub struct Falls {
    pub to: Vec<String>,
    pub damage: u16,
}
/// The wall that stops one, and the way back from it.
#[derive(Clone, Copy)]
pub struct Stop {
    kind: u8,
    pub out: Vec2,
}
impl Stop {
    pub fn hard(&self) -> bool {
        HARD.contains(&self.kind)
    }
    pub fn edge(&self) -> bool {
        EDGES.contains(&self.kind)
    }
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
        let wall = |w: &(f32, f32, f32, f32, u8)| ([Vec2::new(w.0, w.1), Vec2::new(w.2, w.3)], w.4);
        Ok(Self {
            min: f.min.into(),
            step: f.step,
            depth: f.depth,
            base: f.base,
            heights,
            walls: f.walls.iter().filter(|w| w.4 >= FIRST && w.4 != OPEN).map(wall).collect(),
            start: f.start.into(),
            line: Vec2::from_angle(-f.turn * std::f32::consts::TAU),
            falls: None,
            drain: 0,
            blind: None,
        })
    }
    /// With a line to fight along that the camera sees.
    pub fn open(f: &Floor, heights: &[u8]) -> Result<Self> {
        let mut g = Self::new(f, heights).with_context(|| f.file.clone())?;
        g.turn();
        Ok(g)
    }
    /// Turns the line about the start.
    pub fn turn(&mut self) {
        let g = self;
        // the disc's way to stand, unless a wall is where the camera wants to be
        let blind = |way: f32| {
            let line = Vec2::from_angle(way).rotate(g.line);
            1. - [-1., 0., 1.]
                .map(|x| g.free(g.start + line * x, g.start + line * x + line.perp() * 4.))
                .iter()
                .fold(1., |a: f32, b| a.min(*b))
        };
        let ways = [0., 0.4, -0.4, 0.8, -0.8, 1.2, -1.2, 1.6, -1.6, 2.2, -2.2, 3.1];
        let way = ways.into_iter().min_by(|a, b| blind(*a).total_cmp(&blind(*b))).unwrap_or(0.);
        g.line = Vec2::from_angle(way).rotate(g.line);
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
    pub fn water(&self, p: Vec2) -> bool {
        let q = ((p - self.min) / self.step).round();
        let inside = q.min_element() >= 0. && q.y < self.depth as f32;
        inside && self.heights.get(q.x as usize * self.depth + q.y as usize).is_some_and(|h| h >> 12 & 7 == WATER)
    }
    /// How far one sees from `a` towards `b`, as a part of the way.
    pub fn free(&self, a: Vec2, b: Vec2) -> f32 {
        self.walls.iter().filter_map(|w| cross(a, b, w.0[0], w.0[1])).fold(1., f32::min)
    }
    /// The same for the camera: past walls and what is as good as one. What `a` is next to does not count.
    pub fn sees(&self, a: Vec2, b: Vec2) -> f32 {
        const NEXT: f32 = 0.3;
        let free = self.free(a, b);
        let Some((map, bits)) = &self.blind else { return free };
        let far = a.distance(b);
        let steps = (far * free / (map.step * 0.7)).ceil() as usize;
        (0..=steps)
            .map(|i| (i as f32 * map.step * 0.7 / far.max(1e-3)).min(free))
            .find(|part| {
                let at = ((a.lerp(b, *part) - Vec2::from(map.min)) / map.step).floor();
                let inside = at.min_element() >= 0. && at.max_element() < map.side as f32;
                let n = if inside { at.x as usize * map.side + at.y as usize } else { usize::MAX };
                part * far > NEXT && bits.get(n / 8).is_some_and(|b| b >> (n % 8) & 1 != 0)
            })
            .unwrap_or(free)
    }
    /// Where one gets who wants to go from `from` to `to`: along the walls, never through one; and what stopped them.
    pub fn keep(&self, from: Vec2, to: Vec2) -> (Vec2, Option<Stop>) {
        let (mut p, mut stop) = (to, None);
        for _ in 0..3 {
            for ([a, b], kind) in &self.walls {
                let along = *b - *a;
                let near = *a + along * ((p - *a).dot(along) / along.length_squared().max(1e-9)).clamp(0., 1.);
                let side = (from - *a).perp_dot(along);
                let through = cross(from, p, *a, *b).is_some();
                if through || p.distance(near) < GAP - 1e-3 {
                    // back to the side one comes from
                    let out = if near == *a || near == *b { p - near } else { along.perp() * -side.signum() };
                    let out = out.normalize_or(from - near);
                    p = near + out * GAP;
                    stop = stop.or(Some(Stop { kind: *kind, out }));
                }
            }
        }
        (if self.free(from, p) < 1. { from } else { p }, stop)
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
            blind: None,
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
        assert!(g.keep(from, Vec2::new(1., 1.9)).0.distance(Vec2::new(1., 2. - GAP)) < 1e-3);
        assert!(g.keep(from, Vec2::new(1., 5.)).0.y < 2.);
        assert!(g.keep(Vec2::new(0., 3.), Vec2::new(1., 2.1)).0.distance(Vec2::new(1., 2. + GAP)) < 1e-3);
        let stop = g.keep(from, Vec2::new(1., 1.9)).1.unwrap();
        assert!(stop.hard() && !stop.edge() && stop.out == Vec2::NEG_Y);
        assert!(g.keep(from, Vec2::new(1., 1.)).1.is_none());
        assert_eq!(g.free(from, Vec2::new(0., 4.)), 0.5);
        // a machine from x = 2 on, seen from beside and from right next to it
        let mut g = g;
        let map = Blind { file: String::new(), min: [0., 0.], step: 1., side: 4 };
        g.blind = Some((map, vec![0, 0xff]));
        let far = g.sees(from, Vec2::new(4., 0.));
        assert!((0.5..0.7).contains(&far), "{far}");
        assert_eq!(g.sees(from, Vec2::new(-4., 0.)), 1.);
        assert_eq!(g.sees(Vec2::new(2.1, 0.5), Vec2::new(1., 0.5)), 1.);
    }
}
