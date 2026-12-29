//! Local 60 Hz matches. Both players are resolved against the same positions, so attacks can trade.
//!
//! The disc says what a command starts, when and with which limb it hits, for how much, how each opponent reacts, what
//! a throw or a hold does, how far everything carries and how long it lasts. Estimated here: the life total, jumps and
//! falls, when a string may go on, the guard while walking back, the pause of a hit, the order of a throw's damages.
use crate::{
    commands::{self, AHEAD, BACK, DOWN, F, K, Now, P, Ring, UP, Way},
    data::{Bones, Fighter, NONE, Reaction, ground, react, state},
    ground::Ground,
};
use glam::{Vec2, Vec3};
use kumite_sdk::{Input, Key, button};
use std::rc::Rc;

pub const CLOCK: u16 = 60 * 60;
pub const LIFE: u16 = 240;
const READY: u16 = 90;
/// Without an arena.
pub const RADIUS: f32 = 5.;
const FAR: f32 = 4.6;
const APART: f32 = 0.5;
const GRAVITY: f32 = 0.0059;
/// How long the picture takes from one motion to the next.
pub const BLEND: u8 = 6;
/// Hips lower than this are on the floor.
const LOW: f32 = 0.36;
/// How far away a throw catches.
const REACH: f32 = 1.15;

/// Actions every fighter has under the same number.
mod common {
    pub const STANCE: u16 = 0;
    pub const WALK: [u16; 2] = [1, 2];
    pub const DASH: [u16; 2] = [3, 4];
    pub const RUN: u16 = 5;
    pub const CROUCH: [u16; 3] = [0xa, 0xb, 0xc];
    pub const SIDE: [u16; 2] = [0x30, 0x31];
    /// Ahead, up, back.
    pub const JUMP: [u16; 3] = [0x36, 0x37, 0x3e];
    pub const LAND: u16 = 0x40;
    pub const RISE: std::ops::Range<u16> = 0x46..0x4e;
    pub const LIE: std::ops::Range<u16> = 0x6e..0x70;
    pub const GUARD: [u16; 2] = [0xd0, 0xd1];
    /// High, middle and low.
    pub const PUNCH: u16 = 0x8a;
    pub const KICK: u16 = 0x8d;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arcade,
    Solo,
    Versus,
    Practice,
    Demo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Doing {
    /// Standing, walking, crouching, guarding: a command can start.
    Free,
    /// A step, dash or taunt: a command can start, a direction not.
    Step,
    Attack,
    Jump,
    JumpAttack,
    Land,
    /// Reaching for a throw.
    Grab,
    /// Waiting for an attack to hold.
    Hold,
    /// Doing a throw or hold, or suffering it.
    Throw,
    Thrown,
    Blocked,
    Hit,
    /// Knocked off the feet, in the air.
    Fall,
    Down,
    Rise,
    Stomp,
    Win,
}
use Doing::*;

#[derive(Clone)]
pub struct Player {
    pub fighter: usize,
    /// Where the hips are.
    pub pos: Vec2,
    /// Above the floor, besides what the motion has.
    pub height: f32,
    /// The floor's own height where they are.
    pub floor: f32,
    pub face: Vec2,
    pub hp: u16,
    pub doing: Doing,
    pub action: u16,
    pub motion: u16,
    pub frame: u16,
    /// The bones when this motion started, and how long ago.
    pub was: Option<Bones>,
    pub fresh: u8,
    pub combo: u8,
    chain: u8,
    rise: f32,
    drift: Vec2,
    /// Ticks since the last command: presses before it are done with.
    since: i16,
    ring: Ring,
    /// Buttons of the last ticks not in the ring yet, to take two for one press.
    wait: (u8, u8),
    /// Hits of this motion that met something, one bit each.
    struck: u32,
    juggled: i32,
    /// Damages still to come of a throw: how much, at which frame.
    owed: Vec<(u16, u16)>,
    lie: u16,
    /// The last place that was on the floor.
    stood: Vec2,
    /// When a hit's or guard's motion is cut short.
    until: u16,
    /// Guarded crouching.
    low: bool,
    /// Whose file the motion is from, when it is not their own: who throws has the victim's motions too.
    lent: Option<usize>,
}

impl Player {
    fn new(fighter: usize, x: f32) -> Self {
        Self {
            fighter,
            pos: Vec2::new(x, 0.),
            height: 0.,
            floor: 0.,
            face: Vec2::new(-x.signum(), 0.),
            hp: LIFE,
            doing: Free,
            action: common::STANCE,
            motion: 0,
            frame: 0,
            was: None,
            fresh: BLEND,
            combo: 0,
            chain: 0,
            rise: 0.,
            drift: Vec2::ZERO,
            since: 0,
            ring: Ring::default(),
            wait: (0, 0),
            struck: 0,
            juggled: 0,
            owed: vec![],
            lie: 0,
            stood: Vec2::new(x, 0.),
            until: NONE,
            low: false,
            lent: None,
        }
    }
    /// Who has this motion.
    fn from<'a>(&self, all: &'a [Fighter]) -> &'a Fighter {
        &all[self.lent.unwrap_or(self.fighter)]
    }
    pub fn bones(&self, all: &[Fighter]) -> Bones {
        let sizes = &all[self.fighter].skeleton;
        self.from(all).bones(sizes, self.motion, self.frame, self.pos, self.floor + self.height, self.face)
    }
    /// The bones as they are seen: from the last motion over into this one.
    pub fn seen(&self, all: &[Fighter]) -> Bones {
        let mut now = self.bones(all);
        if let Some(was) = &self.was
            && self.fresh < BLEND
        {
            let t = f32::from(self.fresh + 1) / f32::from(BLEND + 1);
            for (n, w) in now.iter_mut().zip(was) {
                *n = (w.0.slerp(n.0, t), w.1.lerp(n.1, t));
            }
        }
        now
    }
    fn play(&mut self, all: &[Fighter], doing: Doing, motion: u16) {
        self.was = Some(self.seen(all));
        self.lent = None;
        self.until = NONE;
        self.fresh = 0;
        self.doing = doing;
        self.motion = motion;
        self.frame = 0;
        self.struck = 0;
        self.owed.clear();
    }
    fn act(&mut self, all: &[Fighter], doing: Doing, action: u16) {
        self.play(all, doing, all[self.fighter].action(action).0);
        self.action = action;
    }
    fn go(&mut self, all: &[Fighter], doing: Doing, action: u16) {
        if self.action != action || self.doing != doing {
            self.act(all, doing, action);
        }
    }
    fn react(&mut self, all: &[Fighter], doing: Doing, r: Reaction) {
        self.play(all, doing, r.0);
        self.action = NONE;
        self.until = if r.2 == 255 { NONE } else { r.2.into() };
    }
    fn airborne(&self) -> bool {
        matches!(self.doing, Jump | JumpAttack | Fall)
    }
    fn crouching(&self) -> bool {
        self.doing == Free && (common::CROUCH.contains(&self.action) || self.action == common::GUARD[1])
    }
    fn guarding(&self) -> bool {
        self.doing == Free && common::GUARD.contains(&self.action)
    }
    pub fn untouchable(&self) -> bool {
        matches!(self.doing, Throw | Thrown | Down | Rise | Win) || self.juggled > 5
    }
    pub fn looped(&self) -> bool {
        self.doing == Free || self.doing == Win || (self.doing == Down && common::LIE.contains(&self.action))
    }

    /// Lies down or gets up with the motion that starts most like the last one ended.
    fn turn_into(&mut self, all: &[Fighter], doing: Doing, from: std::ops::Range<u16>) {
        let f = &all[self.fighter];
        let now = self.bones(all);
        // which way the hips look (up or down), and along the floor from them to the chest
        let flat = |v: Vec3| Vec2::new(v.x, v.z).normalize_or(Vec2::Y);
        let look = |b: &Bones| ((b[2].0 * Vec3::Z).y, flat(b[0].1 - b[2].1));
        let (up, along) = look(&now);
        let of = |a: u16| look(&f.bones(&f.skeleton, f.action(a).0, 0, Vec2::ZERO, 0., Vec2::Y));
        let near = |a: &u16| {
            let (u, w) = of(*a);
            // the head's side as the face has it now
            (u - up).abs() + 0.2 * ground(self.face, w.x, w.y).distance(along)
        };
        let Some(best) = from.min_by(|a, b| near(a).total_cmp(&near(b))) else { return };
        // lying, the new motion is turned so that the body stays where it is
        let own = of(best).1;
        self.act(all, doing, best);
        self.face = Vec2::new(own.perp_dot(along), own.dot(along)).normalize_or(self.face);
        // (`ground` turns the other way round than a plain rotation does)
        self.face.x = -self.face.x;
    }

    /// The pad as the game has it: forward and back, and presses a tick or two apart as one.
    fn read(&mut self, pad: u16, right: bool) {
        let mut held = 0;
        let (ahead, back) = if right { (button::RIGHT, button::LEFT) } else { (button::LEFT, button::RIGHT) };
        for (b, to) in [
            (1, P),
            (2, K),
            (4, F),
            (8, F | P),
            (button::TARGET | button::SHOULDERS.iter().sum::<u16>(), F),
            (button::UP, UP),
            (button::DOWN, DOWN),
            (ahead, AHEAD),
            (back, BACK),
        ] {
            held |= if pad & b != 0 { to } else { 0 };
        }
        for (a, b) in [(UP, DOWN), (AHEAD, BACK)] {
            if held & (a | b) == a | b {
                held &= !(a | b);
            }
        }
        let last = self.ring.held() & 0xf;
        let new = held & 0xf & !last;
        self.wait = match self.wait {
            _ if new == 0 && self.wait.1 == 0 => (0, 0),
            (0, 0) => (new, 2),
            (w, n) => (w | new, n.saturating_sub(1)),
        };
        let buttons = if self.wait.1 > 0 { last & held } else { held & 0xf | self.wait.0 };
        if self.wait.1 == 0 {
            self.wait = (0, 0);
        }
        self.ring.push(held & 0xf0 | buttons);
        self.since = self.since.saturating_add(1).min(900);
    }

    /// The action a command asks for now.
    fn choose(&self, f: &Fighter, now: &Now, ended: bool) -> Option<u16> {
        let look = |sets: &[usize], within: i16| {
            let (ago, buttons) = self.ring.press(within.min(self.since - 1))?;
            let sets = if sets.is_empty() {
                let n = commands::set(buttons);
                match self.doing {
                    Attack => vec![n + 7],
                    _ if now.crouching => vec![3, n],
                    _ if common::JUMP.contains(&now.action) => vec![7, n],
                    _ => vec![n],
                }
            } else {
                sets.to_vec()
            };
            let found = sets.iter().find_map(|&s| commands::find(f.sets.get(s)?, &self.ring, ago, now));
            // what every fighter has is not in their own sets
            let plain = matches!(self.doing, Free | Step | Land).then(|| {
                let way = self.ring.held();
                let level = if way & AHEAD != 0 { 1 } else { 2 * u16::from(way & DOWN != 0) };
                match buttons {
                    P => Some(common::PUNCH + level),
                    K => Some(common::KICK + level),
                    3 => f.grab(),
                    _ => None,
                }
            });
            found.or(plain.flatten())
        };
        match self.doing {
            Free | Step | Land => look(&[], 10),
            Attack => {
                let [start, active, _, more] = f.frames(self.action);
                (self.frame >= start + active + more).then(|| look(&[], self.frame as i16)).flatten()
            }
            Jump => {
                let k = common::JUMP.iter().position(|&a| a == self.action)?;
                look(&[[9, 8, 10][k]], 10)
            }
            Throw if ended => look(&[5, 16], self.frame as i16),
            _ => None,
        }
    }

    /// Starts a command's action.
    fn start(&mut self, all: &[Fighter], action: u16) {
        let f = &all[self.fighter];
        let doing = match (self.doing, f.action(action).2) {
            (Jump, _) => JumpAttack,
            (_, state::GRAB) => Grab,
            (_, state::HOLD) => Hold,
            (_, state::STOMP) => Stomp,
            (_, s) if state::strikes(s) => Attack,
            _ => Step,
        };
        // an attack in a jump is the same jump, with the attack in it
        let at = if doing == JumpAttack { self.frame.min(f.frames(action)[0].saturating_sub(3)) } else { 0 };
        self.act(all, doing, action);
        self.frame = at;
        self.since = 0;
    }

    /// One tick of the motion and of what follows it.
    fn advance(&mut self, all: &[Fighter], toward: Vec2, danger: bool) {
        let f = self.from(all);
        self.frame += 1;
        self.fresh = (self.fresh + 1).min(BLEND);
        let length = f.length(self.motion);
        if self.frame < length {
            let (a, b) = (f.root(self.motion, self.frame - 1), f.root(self.motion, self.frame));
            self.pos += ground(self.face, b.x - a.x, b.z - a.z);
        }
        let over = self.frame >= length.min(self.until);
        if self.looped() && over {
            self.frame = 0;
        }
        match self.doing {
            Jump | JumpAttack | Fall => {
                self.pos += self.drift;
                self.height += self.rise;
                self.rise -= GRAVITY;
                if self.height <= 0. && self.rise < 0. {
                    self.height = 0.;
                    if self.doing == Fall {
                        self.frame = self.frame.min(length - 1);
                        self.turn_into(all, Down, common::LIE);
                    } else {
                        self.act(all, Land, common::LAND);
                    }
                }
            }
            Down => {
                self.lie += 1;
                if !common::LIE.contains(&self.action) {
                    if over {
                        self.frame = length - 1;
                        self.turn_into(all, Down, common::LIE);
                    }
                } else if self.hp > 0 && (self.lie > 60 || (self.lie > 16 && self.ring.held() != 0)) {
                    self.turn_into(all, Rise, common::RISE);
                }
            }
            Free => self.stand(all, toward, danger),
            Step if over => {
                let run = self.action == common::DASH[0] && self.ring.way().way == AHEAD;
                self.settle(all, toward);
                if run {
                    self.act(all, Free, common::RUN);
                }
            }
            Win => {}
            _ if over => {
                self.frame = self.frame.min(length - 1);
                if f.root(self.motion, self.frame).y < LOW {
                    self.turn_into(all, Down, common::LIE);
                } else {
                    self.settle(all, toward);
                }
            }
            _ => {}
        }
    }
    fn settle(&mut self, all: &[Fighter], toward: Vec2) {
        let low = self.from(all).root(self.motion, self.frame).y < 0.6 && self.ring.held() & DOWN != 0;
        self.act(all, Free, if low { common::CROUCH[0] } else { common::STANCE });
        (self.face, self.juggled, self.lie) = (toward, 0, 0);
    }
    fn stand(&mut self, all: &[Fighter], toward: Vec2, danger: bool) {
        self.face = toward;
        let held = self.ring.held();
        let Way { way, age, last, lasted, twice } = self.ring.way();
        let (ahead, back) = (way & AHEAD != 0, way & BACK != 0);
        if held & F != 0 || (back && danger && way & UP == 0) {
            self.go(all, Free, common::GUARD[usize::from(way & DOWN != 0)]);
        } else if way & UP != 0 && age > if way == UP { 5 } else { 3 } {
            // (a guard button that comes a little later makes it a high hold)
            let k = if ahead { 0 } else { 1 + usize::from(back) };
            self.act(all, Jump, common::JUMP[k]);
            self.rise = 0.103;
            self.drift = self.face * [0.04, 0., -0.03][k];
        } else if way & DOWN != 0 {
            self.go(all, Free, common::CROUCH[if ahead { 1 } else { 2 * usize::from(back) }]);
        } else if twice && age < 3 && (way == AHEAD || way == BACK) {
            self.act(all, Step, common::DASH[usize::from(back)]);
        } else if ahead && self.action == common::RUN {
        } else if ahead || back {
            self.go(all, Free, common::WALK[usize::from(back)]);
        } else if way == 0 && age == 1 && lasted < 7 && (last == UP || last == DOWN) {
            self.act(all, Step, common::SIDE[usize::from(last == DOWN)]);
        } else {
            self.go(all, Free, common::STANCE);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Impact {
    pub at: Vec3,
    pub blocked: bool,
    pub age: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Play,
    Result(u16),
}
/// A sound to play now: of a player's voice, or of the common ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Voice(usize, u16),
    Common(u16),
}

pub struct Fight {
    pub mode: Mode,
    pub players: [Player; 2],
    /// From the left of the picture to the right; it turns as the players go round each other.
    pub line: Vec2,
    pub wins: [u8; 2],
    pub phase: Phase,
    pub time: u16,
    pub paused: bool,
    pub impact: Option<Impact>,
    pub round: u16,
    pub ticks: u32,
    pub cues: Vec<Cue>,
    /// The arena's; without one the floor is flat.
    pub ground: Option<Rc<Ground>>,
    /// What to say of the last hit, and for how long yet.
    pub word: Option<(&'static str, u8)>,
    freeze: u8,
    /// Buttons pressed while a hit holds both still.
    late: [u16; 2],
    before: [u16; 2],
    quiet: u16,
    seed: u32,
    cpu: [u16; 2],
    think: [u8; 2],
}

#[derive(PartialEq, Eq, Debug)]
pub enum Event {
    None,
    Hit(usize),
    Finish(usize),
    Continue,
    Leave,
}

/// Of the common sounds: taken for guards, hits (by damage) and falls by their length and strength.
const GUARDED: u16 = 12;
const STRUCK: [u16; 3] = [3, 4, 5];

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2]) -> Self {
        Self {
            mode,
            players: [Player::new(ids[0], -1.), Player::new(ids[1], 1.)],
            line: Vec2::X,
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 2],
            time: CLOCK,
            paused: false,
            impact: None,
            round: 1,
            ticks: 0,
            cues: vec![],
            ground: None,
            word: None,
            freeze: 0,
            late: [0; 2],
            before: [0; 2],
            quiet: 0,
            seed: 9029,
            cpu: [0; 2],
            think: [0; 2],
        }
    }
    pub fn winner(&self) -> Option<usize> {
        let [a, b] = [self.players[0].hp, self.players[1].hp];
        (a != b).then_some(usize::from(a < b))
    }
    pub fn finished(&self) -> bool {
        self.wins.contains(&2)
    }
    fn random(&mut self, below: usize) -> usize {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 16) as usize % below.max(1)
    }

    /// The computer's pad; its commands start directly, from the same lists.
    fn ai(&mut self, all: &[Fighter], i: usize) -> u16 {
        let a = &self.players[i];
        let f = &all[a.fighter];
        // a string goes on, or not
        if a.doing == Attack && a.struck != 0 {
            let [start, active, _, more] = f.frames(a.action);
            if a.frame == start + active + more {
                let next: Vec<u16> = (26..33)
                    .filter_map(|s| f.sets.get(s))
                    .flatten()
                    .filter(|c| commands::plain(c, a.action))
                    .filter_map(|c| commands::action(c))
                    .collect();
                if self.random(10) < 7
                    && let Some(&n) = next.get(self.random(next.len()))
                {
                    self.players[i].start(all, n);
                    self.ready(all, i);
                }
                return 0;
            }
        }
        if self.think[i] > 0 {
            self.think[i] -= 1;
            return self.cpu[i];
        }
        let r = self.random(100);
        self.think[i] = 8 + (r % 13) as u8;
        let (a, b) = (&self.players[i], &self.players[1 - i]);
        let gap = a.pos.distance(b.pos);
        let right = (b.pos - a.pos).dot(self.line) > 0.;
        let (toward, away) = if right { (button::RIGHT, button::LEFT) } else { (button::LEFT, button::RIGHT) };
        // (nobody sees an attack before its first ticks are over)
        let attacked = gap < 2.2 && b.frame > 8 && matches!(b.doing, Attack | JumpAttack);
        self.cpu[i] = match r {
            0..=49 if attacked => 4 | if r.is_multiple_of(3) { button::DOWN } else { 0 },
            0..=54 if gap > 1.5 => toward,
            55..=58 if gap > 1.5 => toward | button::UP,
            59..=62 => away,
            63..=65 => button::DOWN,
            _ => 0,
        };
        if a.doing != Free || b.doing == Win || b.hp == 0 {
            return self.cpu[i];
        }
        if attacked && (50..62).contains(&r) {
            // a hold, for the attack that comes
            let kind = all[b.fighter].attack(b.action).map_or(-1, |t| t.hold);
            let holds = f.sets.get(19).into_iter().flatten().filter_map(|c| commands::action(c));
            let caught =
                holds.filter(|&n| f.action(n).2 == state::HOLD && caught(f, n, kind).is_some()).collect::<Vec<_>>();
            if let Some(&n) = caught.get(self.random(caught.len())) {
                self.players[i].start(all, n);
                self.ready(all, i);
            }
        } else if !attacked && (gap < 1.6 || (gap < 2.4 && r > 80)) && r >= 35 {
            let down = b.doing == Down;
            let sets: &[usize] = if r > 90 && gap < REACH { &[22] } else { &[20, 21, 21, 20, 23, 24] };
            let set = sets[self.random(sets.len())];
            let list: Vec<u16> = f
                .sets
                .get(set)
                .into_iter()
                .flatten()
                .filter(|c| commands::plain(c, NONE))
                .filter_map(|c| commands::action(c))
                .filter(|&n| {
                    let s = f.action(n).2;
                    if set == 22 { s == state::GRAB } else { state::strikes(s) }
                })
                .chain(match set {
                    20 => (common::PUNCH..common::KICK).collect::<Vec<_>>(),
                    21 => (common::KICK..common::KICK + 3).collect(),
                    22 => f.grab().into_iter().collect(),
                    _ => vec![],
                })
                .collect();
            if !down && let Some(&n) = list.get(self.random(list.len())) {
                self.players[i].start(all, n);
                self.ready(all, i);
            }
        }
        self.cpu[i]
    }

    /// What a new action needs of the two: attacks go towards the other.
    fn ready(&mut self, all: &[Fighter], i: usize) {
        let toward = (self.players[1 - i].pos - self.players[i].pos).normalize_or(self.line);
        let p = &mut self.players[i];
        p.face = toward;
        self.sound(all, i);
    }

    /// The sounds the script has for this frame.
    fn sound(&mut self, all: &[Fighter], i: usize) {
        let p = &self.players[i];
        let Some(script) = p.from(all).script(p.motion) else { return };
        for &[_, id] in script.1.iter().filter(|s| s[0] == p.frame) {
            match id {
                0..0x100 => self.cues.push(Cue::Common(id)),
                0x1000..0x2500 => self.cues.push(Cue::Voice(p.fighter, id & 0xff)),
                _ => {}
            }
        }
    }

    fn space(&mut self) {
        let [a, b] = &mut self.players;
        let between = b.pos - a.pos;
        let tied = |p: &Player| matches!(p.doing, Throw | Thrown);
        let over = (a.height - b.height).abs() > 0.8;
        if !over && !tied(a) && !tied(b) && a.doing != Down && b.doing != Down {
            let axis = between.normalize_or(self.line);
            let push = (APART - between.length()).max(0.) * 0.5;
            a.pos -= axis * push;
            b.pos += axis * push;
        }
        // neither leaves the picture or the ring; one held by the other is moved with them
        let axis = (b.pos - a.pos).normalize_or(self.line) * (a.pos.distance(b.pos) - FAR).max(0.) * 0.5;
        a.pos += axis;
        b.pos -= axis;
        let back = |p: Vec2, from: Vec2| {
            self.ground.as_ref().map_or_else(|| p.clamp_length_max(RADIUS), |g| g.keep(from, p)) - p
        };
        let (da, db) = (back(a.pos, a.stood), back(b.pos, b.stood));
        if tied(a) && tied(b) {
            let d = if da.length() > db.length() { da } else { db };
            a.pos += d;
            b.pos += d;
            a.pos += back(a.pos, a.stood);
            b.pos += back(b.pos, b.stood);
        } else {
            a.pos += da;
            b.pos += db;
        }
        for p in [a, b] {
            p.stood = p.pos;
            p.floor = self.ground.as_ref().map_or(0., |g| g.height(p.pos));
        }
        let between = self.players[1].pos - self.players[0].pos;
        // the picture turns with the players, but not round when one passes the other
        let now = between.normalize_or(self.line);
        let now = if now.dot(self.line) < 0. { -now } else { now };
        if between.length() > 0.4 && !tied(&self.players[0]) {
            self.line = self.line.lerp(now, 0.2).normalize_or(self.line);
        }
    }

    fn hurt(&mut self, j: usize, damage: u16) {
        let least = u16::from(self.mode == Mode::Practice);
        let b = &mut self.players[j];
        b.hp = b.hp.saturating_sub(damage).max(least);
        b.chain = 0;
        self.quiet = 0;
        let a = &mut self.players[1 - j];
        a.combo = if a.chain > 0 { a.combo.saturating_add(1) } else { 1 };
        a.chain = 50;
        self.cues.push(Cue::Common(STRUCK[usize::from(damage >= 18) + usize::from(damage >= 30)]));
    }

    /// Player i starts throw or hold `action`; the other suffers the action after it.
    fn throw(&mut self, all: &[Fighter], i: usize, action: u16) -> bool {
        let f = &all[self.players[i].fighter];
        let what = f.action(action);
        let list = if what.2 == state::HELD { &f.holds } else { &f.throws };
        let victim = f.action(action + 1).0;
        let Some(pair) = list.get(usize::from(what.3)) else { return false };
        if !f.has(what.0) || !f.has(victim) {
            return false;
        }
        let counter = matches!(self.players[1 - i].doing, Attack | Grab) && what.2 == state::HELD;
        let [a, b] = &mut self.players;
        let (a, b) = if i == 0 { (a, b) } else { (b, a) };
        a.act(all, Throw, action);
        a.since = 0;
        // both motions are in the attacker's space
        let place = a.pos - ground(a.face, f.root(a.motion, 0).x, f.root(a.motion, 0).z);
        b.was = Some(b.seen(all));
        (b.lent, b.doing, b.action, b.motion, b.frame, b.fresh) = (Some(a.fighter), Thrown, NONE, victim, 0, 0);
        let root = f.root(victim, 0);
        b.face = a.face;
        b.pos = place + ground(a.face, root.x, root.z + pair.apart);
        (b.height, b.rise, b.juggled, b.lie) = (0., 0., 0, 0);
        let (length, n) = (f.length(victim), pair.damage.len() as u16);
        let damages = pair.damage.iter().filter(|d| **d > 0).map(|&d| if counter { d * 5 / 4 } else { d });
        b.owed = damages.enumerate().map(|(k, d)| (d, (length * 3 / 4 * (k as u16 + 1) / n).max(1))).collect();
        self.think = [20; 2];
        true
    }

    fn contact(&mut self, all: &[Fighter]) -> Event {
        let mut event = Event::None;
        let before = self.players.clone();
        for i in 0..2 {
            let (a, b) = (&before[i], &before[1 - i]);
            let f = &all[a.fighter];
            if self.players[i].doing != a.doing {
                continue; // caught by the other just now
            }
            let gap = a.pos.distance(b.pos);
            match a.doing {
                Attack | JumpAttack => {
                    if b.untouchable() {
                        continue;
                    }
                    let [start, active, ..] = f.frames(a.action);
                    let list = f.script(a.motion).map(|s| s.0.as_slice()).unwrap_or_default();
                    let whole = [[start + 1, start + active + 1, 1]];
                    let list = if list.is_empty() { &whole } else { list };
                    let on = |h: &&[u16; 3]| (h[0]..h[1].max(h[0] + 1)).contains(&a.frame);
                    let Some((k, h)) = list.iter().take(32).enumerate().find(|(_, h)| on(h)) else { continue };
                    if a.struck >> k & 1 == 0
                        && let Some(at) = touch(all, a, b, usize::from(h[2]))
                    {
                        event = self.strike(all, 1 - i, a, b, at, 1 << k, event);
                    }
                }
                Grab => {
                    let [start, active, ..] = f.frames(a.action);
                    if a.struck == 0
                        && (start..=start + active).contains(&a.frame)
                        && gap < REACH
                        && b.height == 0.
                        && !b.untouchable()
                        && b.doing != Hit
                        && b.doing != Blocked
                    {
                        let behind = a.face.dot(b.face) > 0.3;
                        let column = 4 * usize::from(b.crouching()) + 2 * usize::from(behind);
                        let row = f.grabs.get(usize::from(f.action(a.action).3));
                        let act = row
                            .and_then(|r| r.get(column))
                            .copied()
                            .filter(|&n| n < 0xfff0 && f.action(n).2 == state::THROW);
                        self.players[i].struck = 1;
                        if let Some(n) = act
                            && self.throw(all, i, n)
                        {
                            event = Event::Hit(1 - i);
                        }
                    }
                }
                Stomp => {
                    let what = f.action(a.action);
                    if a.struck == 0
                        && a.frame >= f.frames(a.action)[0]
                        && b.doing == Down
                        && b.lie < 200
                        && gap < 1.4
                        && let Some(s) = f.stomps.get(usize::from(what.3))
                    {
                        self.players[i].struck = 1;
                        let g = &all[b.fighter];
                        let (turn, hips) = b.bones(all)[2];
                        let up = (turn * Vec3::Z).y > 0.;
                        let act = s.victim[usize::from(!up)];
                        self.hurt(1 - i, s.damage.iter().sum());
                        self.impact = Some(Impact { at: hips, blocked: false, age: 0 });
                        if act != NONE && g.has(g.action(act).0) {
                            self.players[1 - i].act(all, Down, act);
                        }
                        event = Event::Hit(1 - i);
                    }
                }
                _ => {}
            }
        }
        self.space();
        event
    }

    /// Attack of `a` on `b` (both as they were), player j, at `at`.
    #[allow(clippy::too_many_arguments)]
    fn strike(&mut self, all: &[Fighter], j: usize, a: &Player, b: &Player, at: Vec3, bit: u32, none: Event) -> Event {
        let (f, g) = (&all[a.fighter], &all[b.fighter]);
        let Some(attack) = f.attack(a.action) else { return none };
        let behind = usize::from(a.face.dot(b.face) > 0.3);
        // a hold that is for this kind of attack
        if b.doing == Hold
            && behind == 0
            && b.frame <= g.frames(b.action)[1]
            && let Some(n) = caught(g, b.action, attack.hold)
        {
            self.players[j].face = -a.face;
            if self.throw(all, j, n) {
                self.word = Some(("HOLD", 60));
                self.freeze = 6;
                return Event::Hit(1 - j);
            }
        }
        let reaction = |k: usize| g.reaction(*attack.reactions.get(k)?);
        let guards = b.guarding() || b.doing == Blocked;
        let low = b.crouching() || (b.doing == Blocked && b.low);
        if guards && behind == 0 {
            let k = react::GUARD + if low { react::CROUCH } else { 0 };
            if let Some(r) = reaction(k).filter(|r| r.1 == state::GUARD) {
                let p = &mut self.players[j];
                p.react(all, Blocked, r);
                (p.low, p.face) = (low, -a.face);
                self.impact = Some(Impact { at, blocked: true, age: 0 });
                self.cues.push(Cue::Common(GUARDED));
                self.freeze = 4;
                self.players[1 - j].struck |= bit;
                return none;
            }
        }
        let counter = matches!(b.doing, Attack | Grab | Hold | Stomp);
        let air = b.airborne() || b.height > 0.1;
        let first = if air {
            react::AIR
        } else {
            behind + if low { react::CROUCH } else { react::STAND } + if counter { react::COUNTER } else { 0 }
        };
        let Some(mut r) = reaction(first) else { return none };
        self.players[1 - j].struck |= bit;
        let mut damage = f32::from(attack.damage);
        if counter {
            damage *= 1.25;
            self.word = Some((if b.doing == Attack { "COUNTER" } else { "HI COUNTER" }, 60));
        }
        damage *= 0.7f32.powi(b.juggled.max(0));
        self.hurt(j, (damage as u16).max(1));
        // the last blow throws off the feet
        let falls = |m: u16| g.root(m, g.length(m) - 1).y < LOW;
        if self.players[j].hp == 0
            && !falls(r.0)
            && let Some(other) = reaction(react::AIR)
        {
            r = other;
        }
        if !g.has(r.0) {
            return none;
        }
        let p = &mut self.players[j];
        p.react(all, Hit, r);
        p.face = if behind == 1 { a.face } else { -a.face };
        let start = g.root(r.0, 0).y;
        let hips = b.from(all).root(b.motion, b.frame).y;
        if air || start < LOW {
            // these motions lie from their first frame: the game lifts them
            p.doing = Fall;
            p.height = (b.height + hips - start).max(0.05);
            p.rise = if air { 0.055 } else { 0.095 };
            p.drift = a.face * 0.018;
            p.juggled += 1;
        }
        self.impact = Some(Impact { at, blocked: false, age: 0 });
        self.freeze = if damage >= 28. { 8 } else { 5 };
        Event::Hit(j)
    }

    fn next_round(&mut self) {
        let mut next = Self::new(self.mode, [self.players[0].fighter, self.players[1].fighter]);
        next.wins = self.wins;
        next.round = self.round.saturating_add(1);
        next.seed = self.seed;
        let ground = self.ground.take();
        *self = next;
        if let Some(g) = ground {
            self.stand(g);
        }
    }

    /// Into the arena, where its fights start.
    pub fn stand(&mut self, g: Rc<Ground>) {
        self.line = g.line;
        for (p, side) in self.players.iter_mut().zip([-1., 1.]) {
            p.pos = g.start + g.line * side;
            p.face = g.line * -side;
            p.stood = p.pos;
            p.floor = g.height(p.pos);
        }
        self.ground = Some(g);
    }

    pub fn tick(&mut self, all: &[Fighter], input: &Input) -> Event {
        self.cues.clear();
        let key = |k| input.keys.iter().any(|v| v.1 == k);
        if key(Key::Back) {
            return Event::Leave;
        }
        if self.mode == Mode::Demo && key(Key::Start) {
            self.mode = Mode::Solo;
            self.paused = false;
            return Event::None;
        }
        if input.blurred {
            self.paused = true;
        } else if key(Key::Start) {
            if matches!(self.phase, Phase::Result(n) if n >= 45) && self.finished() {
                return Event::Continue;
            }
            if !matches!(self.phase, Phase::Result(_)) || self.paused {
                self.paused = !self.paused;
            }
            return Event::None;
        }
        if self.paused {
            if key(Key::Button(2)) {
                let ground = self.ground.take();
                *self = Self::new(self.mode, [self.players[0].fighter, self.players[1].fighter]);
                if let Some(g) = ground {
                    self.stand(g);
                }
            }
            return Event::None;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.impact = self.impact.filter(|h| h.age < 14).map(|h| Impact { age: h.age + 1, ..h });
        self.word = self.word.filter(|w| w.1 > 1).map(|w| (w.0, w.1 - 1));
        let playing = match self.phase {
            Phase::Ready(n) => {
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                for p in &mut self.players {
                    p.frame = (p.frame + 1) % all[p.fighter].length(p.motion);
                }
                return Event::None;
            }
            Phase::Result(n) => {
                self.phase = Phase::Result(n.saturating_add(1));
                if n >= 210 {
                    if !self.finished() {
                        self.next_round();
                        return Event::None;
                    } else if self.mode == Mode::Demo {
                        return Event::Leave;
                    }
                }
                if n >= 50
                    && let Some(i) = self.winner()
                    && self.players[i].doing == Free
                {
                    let f = &all[self.players[i].fighter];
                    let pose = f.first(25, state::TAUNT).filter(|&a| f.has(f.action(a).0));
                    self.players[i].act(all, Win, pose.unwrap_or(common::STANCE));
                }
                false
            }
            Phase::Play => true,
        };
        let mut pads = [input.pads[0], input.pads[1]];
        if !playing {
            pads = [0; 2];
        }
        if self.freeze > 0 {
            self.freeze -= 1;
            for (i, &pad) in pads.iter().enumerate() {
                self.late[i] |= pad & !self.before[i] & 0xf;
            }
            return Event::None;
        }
        if playing {
            if self.mode == Mode::Demo {
                pads[0] = self.ai(all, 0);
            }
            match self.mode {
                Mode::Practice => pads[1] = 0,
                Mode::Versus => {}
                _ => pads[1] = self.ai(all, 1),
            }
        }
        self.before = pads;
        let between = self.players[1].pos - self.players[0].pos;
        let toward = between.normalize_or(self.line);
        let ways = [toward, -toward];
        for i in 0..2 {
            let right = ways[i].dot(self.line) > 0.;
            let late = std::mem::take(&mut self.late[i]);
            self.players[i].read(pads[i] | late, right);
        }
        for i in 0..2 {
            let b = &self.players[1 - i];
            let danger = between.length() < 2.4 && matches!(b.doing, Attack | JumpAttack);
            let foe = &all[b.fighter];
            let a = &self.players[i];
            let f = &all[a.fighter];
            let ended = a.doing == Throw && a.frame + 1 >= f.length(a.motion);
            // up is held a moment before the jump: commands with up are asked as if it had begun
            let Way { way, age, .. } = a.ring.way();
            let jumps = a.doing == Free && way & UP != 0;
            let now = Now {
                action: if jumps {
                    common::JUMP[if way & AHEAD != 0 {
                        0
                    } else if way & BACK != 0 {
                        2
                    } else {
                        1
                    }]
                } else {
                    a.action
                },
                frame: if jumps { age } else { a.frame as i16 },
                state: f.action(a.action).2,
                crouching: a.crouching(),
                guarding: a.guarding() && a.ring.held() & F != 0 && a.ring.press(0).is_none(),
                gap: between.length(),
                foe: b.action,
                foe_frame: b.frame as i16,
                foe_state: foe.action(b.action).2,
                foe_down: b.doing == Down,
            };
            if playing
                && let Some(n) = a.choose(f, &now, ended)
                && f.has(f.action(n).0)
            {
                if f.action(n).2 == state::THROW {
                    // the next part of a throw, or one for somebody who lies
                    if (ended && b.doing == Thrown) || (!ended && b.doing == Down && between.length() < REACH) {
                        self.throw(all, i, n);
                    }
                } else if a.doing != Throw {
                    self.players[i].start(all, n);
                    self.players[i].face = ways[i];
                }
            }
            let p = &mut self.players[i];
            p.advance(all, ways[i], danger);
            p.chain = p.chain.saturating_sub(1);
            if p.chain == 0 {
                p.combo = 0;
            }
            if p.doing != Win {
                self.sound(all, i);
            }
            let p = &self.players[i];
            let due: u16 = p.owed.iter().filter(|o| o.1 == p.frame).map(|o| o.0).sum();
            if due > 0 {
                self.hurt(i, due);
                self.impact = Some(Impact { at: self.players[i].bones(all)[0].1, blocked: false, age: 0 });
            }
        }
        if !playing {
            self.space();
            return Event::None;
        }
        let event = self.contact(all);
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = LIFE;
            }
        } else {
            self.time = self.time.saturating_sub(1);
            if self.time == 0 || self.players.iter().any(|p| p.hp == 0) {
                self.phase = Phase::Result(0);
                if let Some(i) = self.winner() {
                    self.wins[i] += 1;
                    return Event::Finish(i);
                }
            }
        }
        event
    }
}

/// The action with which hold `action` catches an attack of `kind`.
pub fn caught(f: &Fighter, action: u16, kind: i16) -> Option<u16> {
    let column = usize::try_from(kind).ok()?;
    let with = |hold: u16| {
        let row = f.held.get(2 * usize::from(f.action(hold).3))?;
        row.get(column).copied().filter(|&n| n != 0 && f.action(n).2 == state::HELD)
    };
    // the middle holds, for punches and for kicks, stand in for each other (0xa74xx)
    with(action).or_else(|| match action {
        0x74 => with(0x75),
        0x75 => with(0x74),
        _ => None,
    })
}

/// Where the limbs of list `parts` meet the other's body.
fn touch(all: &[Fighter], a: &Player, b: &Player, parts: usize) -> Option<Vec3> {
    // two bones and how thick the body is between them
    const BODY: [(usize, usize, f32); 11] = [
        (1, 1, 0.16),
        (1, 0, 0.14),
        (0, 2, 0.2),
        (6, 7, 0.13),
        (7, 3, 0.1),
        (12, 13, 0.13),
        (13, 9, 0.1),
        (8, 4, 0.09),
        (14, 10, 0.09),
        (6, 2, 0.16),
        (12, 2, 0.16),
    ];
    let f = &all[a.fighter];
    let (mine, theirs) = (a.bones(all), b.bones(all));
    let list = f.parts.get(parts).filter(|p| !p.is_empty()).or_else(|| f.parts.get(1))?;
    list.iter().find_map(|&(bone, sphere)| {
        let (turn, at) = mine.get(bone)?;
        let [x, y, z, r] = f.spheres.get(sphere)?.map(|v| v as f32);
        let at = *at + *turn * Vec3::new(x, y, z);
        BODY.iter().find_map(|&(p, q, thick)| {
            let (p, q) = (theirs[p].1, theirs[q].1);
            let along = (q - p).length_squared();
            let t = if along > 0. { ((at - p).dot(q - p) / along).clamp(0., 1.) } else { 0. };
            let near = p.lerp(q, t);
            (near.distance(at) < r + thick).then(|| at.lerp(near, 0.5))
        })
    })
}
