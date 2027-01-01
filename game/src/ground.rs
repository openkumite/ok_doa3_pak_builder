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
/// What the kinds are for one who is thrown at them: an edge (where there is something below), a wall. The rest only stops.
const EDGES: [u8; 4] = [12, 13, 14, 24];
const HARD: [u8; 9] = [10, 11, 12, 13, 16, 17, 20, 21, 24];
/// Walls as hard as stone everywhere, and those that are in some arenas; the others give way (0xA4DC0).
const STONE: [u8; 2] = [10, 11];
const STONE_IN: [(&str, &[u8]); 4] =
    [("wal", &[16, 17]), ("cas", &[12, 13, 24]), ("hon", &[12, 13, 24]), ("jc2", &[12, 13, 24])];
/// How near to a thing a fighter's middle gets.
const BESIDE: f32 = 0.3;
/// Water on the floor.
const WATER: u16 = 6;

#[derive(Clone)]
pub struct Ground {
    /// The arena's id.
    pub id: String,
    min: Vec2,
    step: f32,
    depth: usize,
    base: f32,
    heights: Vec<u16>,
    walls: Vec<([Vec2; 2], u8)>,
    /// What stands there by itself, where and how thick.
    pub things: Vec<Post>,
    stone: Vec<u8>,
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
/// `Post::kind`: a part of a wall that bursts as somebody falls through it; what comes down with those who fall into the
/// arena. (0: it stands there by itself.)
pub const PANEL: u8 = 1;
pub const DEBRIS: u8 = 2;
/// A letter of a neon sign high over the arena: it bursts as somebody falls past it.
pub const LETTER: u8 = 3;
/// The tower's window, seen from below as they fall out of it.
pub const PANE: u8 = 4;
/// A pillar, a tree, a vase.
#[derive(Clone, Deserialize)]
pub struct Post {
    #[serde(default)]
    pub kind: u8,
    pub at: Vec2,
    pub radius: f32,
    /// How high it is; where the middle of a letter is.
    #[serde(default)]
    pub high: f32,
    /// It is no more after somebody was thrown at it; others only shed something.
    pub breaks: bool,
    /// Which set of the arena's pieces it leaves, and how far from their place.
    pub pieces: Option<(usize, Vec2)>,
    /// Files, how loud, and after how many ticks.
    pub sounds: Vec<(String, f32, u32)>,
}
/// The wall that stops one, and the way back from it.
#[derive(Clone, Copy)]
pub struct Stop {
    kind: u8,
    /// It is as hard as stone.
    pub stone: bool,
    /// Or a thing: its number.
    pub thing: Option<usize>,
    pub out: Vec2,
}
impl Stop {
    pub fn hard(&self) -> bool {
        self.thing.is_some() || HARD.contains(&self.kind)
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
            id: String::new(),
            min: f.min.into(),
            step: f.step,
            depth: f.depth,
            base: f.base,
            heights,
            walls: f.walls.iter().filter(|w| w.4 >= FIRST && w.4 != OPEN).map(wall).collect(),
            things: vec![],
            stone: STONE.into(),
            start: f.start.into(),
            line: Vec2::from_angle(-f.turn * std::f32::consts::TAU),
            falls: None,
            drain: 0,
            blind: None,
        })
    }
    /// What this arena has besides: `id`, its things.
    pub fn with(mut self, id: &str, things: &[Post]) -> Result<Self> {
        ensure!(things.len() <= 64, "{} things in {id}", things.len());
        (self.id, self.things) = (id.into(), things.into());
        self.stone.extend(STONE_IN.iter().filter(|s| s.0 == id).flat_map(|s| s.1));
        Ok(self)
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
    /// The things that stand in one's way, and their numbers.
    fn posts(&self, broken: u64) -> impl Iterator<Item = (usize, &Post)> {
        self.things.iter().enumerate().filter(move |t| t.1.kind == 0 && broken >> t.0 & 1 == 0)
    }
    /// The part of a wall one falls through at `p`.
    pub fn panel(&self, p: Vec2) -> Option<usize> {
        let panels = self.things.iter().enumerate().filter(|t| t.1.kind == PANEL);
        let near = panels.map(|t| (t.0, t.1.at.distance(p))).filter(|t| t.1 < 5.);
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|t| t.0)
    }
    /// The first wall or thing one is thrown at from `a` within `reach` in direction `way`: how far it is.
    pub fn ahead(&self, a: Vec2, way: Vec2, reach: f32, broken: u64) -> Option<(f32, Stop)> {
        let walls = self.walls.iter().filter(|w| HARD.contains(&w.1)).filter_map(|&([b, c], kind)| {
            let part = cross(a, a + way * reach, b, c)?;
            let out = (c - b).perp().normalize_or(-way);
            let out = if out.dot(way) > 0. { -out } else { out };
            Some((part * reach, Stop { kind, stone: self.stone.contains(&kind), thing: None, out }))
        });
        let things = self.posts(broken).filter_map(|(k, t)| {
            let to = t.at - a;
            let far = to.dot(way) - t.radius;
            let hit = far > 0. && far <= reach && to.perp_dot(way).abs() < t.radius.max(0.2);
            hit.then_some((far, Stop { kind: 0, stone: false, thing: Some(k), out: -way }))
        });
        walls.chain(things).min_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// The middles of the edges, and the way back from each.
    #[cfg(test)]
    pub fn edges(&self) -> Vec<(Vec2, Vec2)> {
        let edges = self.walls.iter().filter(|w| EDGES.contains(&w.1));
        let inward = |a: Vec2, b: Vec2| {
            let out = (b - a).perp().normalize();
            let mid = (a + b) / 2.;
            (
                mid,
                if self.free(mid + out * 0.01, mid + out) == 1. && out.dot(self.start - mid) > 0. { out } else { -out },
            )
        };
        edges.map(|&([a, b], _)| inward(a, b)).collect()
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
    /// `broken`: a bit for each thing that is no more.
    pub fn keep(&self, from: Vec2, to: Vec2, broken: u64) -> (Vec2, Option<Stop>) {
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
                    stop = stop.or(Some(Stop { kind: *kind, stone: self.stone.contains(kind), thing: None, out }));
                }
            }
            for (k, t) in self.posts(broken) {
                let way = p - from;
                let near = from + way * ((t.at - from).dot(way) / way.length_squared().max(1e-9)).clamp(0., 1.);
                let reach = t.radius + BESIDE;
                if near.distance(t.at) < reach - 1e-3 {
                    let out = (near - t.at).normalize_or((from - t.at).normalize_or(Vec2::X));
                    p = t.at + out * reach;
                    stop = stop.or(Some(Stop { kind: 0, stone: false, thing: Some(k), out }));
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
    fn a_pillar_stands_until_it_breaks() {
        let f = Floor {
            file: String::new(),
            min: [-4., -4.],
            step: 4.,
            depth: 3,
            base: 0.,
            walls: vec![(-4., 3., 4., 3., 20)],
            start: [0., 0.],
            high: 0.,
            turn: 0.,
            blind: None,
        };
        let post =
            Post { kind: 0, at: Vec2::new(1., 0.), radius: 0.3, high: 2., breaks: true, pieces: None, sounds: vec![] };
        let g = Ground::new(&f, &[0; 18]).unwrap().with("cav", &[post]).unwrap();
        // from the front, past its middle in one step, and beside it
        for to in [Vec2::new(0.8, 0.), Vec2::new(2., 0.)] {
            let (p, stop) = g.keep(Vec2::ZERO, to, 0);
            assert!(p.distance(Vec2::new(0.4, 0.)) < 1e-3, "{p}");
            assert!(stop.is_some_and(|s| s.thing == Some(0) && s.hard() && s.out == Vec2::NEG_X));
        }
        assert_eq!(g.keep(Vec2::new(0., 1.), Vec2::new(2., 1.), 0).0, Vec2::new(2., 1.));
        assert_eq!(g.keep(Vec2::ZERO, Vec2::new(2., 0.), 1).0, Vec2::new(2., 0.));
        // the wall behind is not of stone
        assert!(g.keep(Vec2::ZERO, Vec2::new(0., 2.9), 0).1.is_some_and(|s| s.hard() && !s.stone));
    }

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
        assert!(g.keep(from, Vec2::new(1., 1.9), 0).0.distance(Vec2::new(1., 2. - GAP)) < 1e-3);
        assert!(g.keep(from, Vec2::new(1., 5.), 0).0.y < 2.);
        assert!(g.keep(Vec2::new(0., 3.), Vec2::new(1., 2.1), 0).0.distance(Vec2::new(1., 2. + GAP)) < 1e-3);
        let stop = g.keep(from, Vec2::new(1., 1.9), 0).1.unwrap();
        assert!(stop.hard() && !stop.edge() && stop.out == Vec2::NEG_Y);
        assert!(g.keep(from, Vec2::new(1., 1.), 0).1.is_none());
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
