//! Local 60 Hz matches. Both players are resolved against the same positions, so attacks can trade.
//!
//! The disc says what a command starts, when and with which limb it hits, for how much, how each opponent reacts, what
//! a throw or a hold does, how far everything carries and how long it lasts, how hard counters and juggles hit, how
//! one is launched and falls. Estimated here: jumps, lying and getting up, the guard while walking back.
use crate::{
    camera::{Camera, Shot},
    commands::{self, AHEAD, BACK, DOWN, F, K, Now, P, Ring, UP, Way},
    data::{Bones, Fighter, NONE, Reaction, ground, op, react, state},
    ground::{Ground, Stop},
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
/// The kind of a launch (`Common::gravities`) that jumps fall like.
const PLAIN: [f32; 4] = [0.006, 0.006, 1., 0.];
/// So much damage in one stun, and one falls; after a high counter.
const STUNNED: [u16; 2] = [40, 60];
/// How long the picture takes from one motion to the next.
pub const BLEND: u8 = 6;
/// How long the camera shakes.
pub const SHAKE: u8 = 16;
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
    /// Reactions, with the back to the wall and with the face: thrown at it standing, in the air, at something soft;
    /// over an edge; and the end of a long fall.
    pub const WALL: [u16; 2] = [0x426b, 0x426c];
    pub const WALL_AIR: [u16; 2] = [0x427b, 0x427c];
    pub const EDGE: [u16; 2] = [0x4246, 0x4247];
    pub const FELL: u16 = 0x4251;
    /// High, middle and low.
    pub const PUNCH: u16 = 0x8a;
    pub const KICK: u16 = 0x8d;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The story's ladder; the same against the clock; the same with one life for all of it.
    Story,
    Attack,
    Survival,
    /// Against the computer, against each other, and two computers.
    Solo,
    Versus,
    Watch,
    Practice,
    /// What the title shows when nobody plays.
    Demo,
}
impl Mode {
    pub fn ladder(self) -> bool {
        matches!(self, Mode::Story | Mode::Attack | Mode::Survival)
    }
}

/// What the options set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Rounds to win.
    pub rounds: u8,
    pub life: u16,
    /// Ticks of a round; 0: no end.
    pub time: u16,
    /// 0 to 2: how fast the computer is.
    pub skill: u8,
}
impl Default for Rules {
    fn default() -> Self {
        Self { rounds: 2, life: LIFE, time: CLOCK, skill: 1 }
    }
}
/// What a pause offers.
pub const PAUSE: usize = 4;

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
    /// How they fall (`Common::gravities`).
    pull: [f32; 4],
    /// Frames a tick, and what is left of one.
    pace: f32,
    part: f32,
    /// Ticks the motion stands still.
    still: u16,
    /// Up to which frame the script is done.
    heard: i32,
    /// In a critical stun: its damage so far, whether a high counter began it, from which frame a hold gets out.
    stun: Option<(u16, bool, u16)>,
    /// How the juggle began.
    began: Counter,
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
    /// How many ticks a hit or guard lasts yet (NONE: as long as its motion).
    left: u16,
    /// Guarded crouching.
    low: bool,
    /// Thrown at a wall already.
    slammed: bool,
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
            pull: PLAIN,
            pace: 1.,
            part: 0.,
            still: 0,
            heard: -1,
            stun: None,
            began: Counter::None,
            since: 0,
            ring: Ring::default(),
            wait: (0, 0),
            struck: 0,
            juggled: 0,
            owed: vec![],
            lie: 0,
            stood: Vec2::new(x, 0.),
            left: NONE,
            low: false,
            slammed: false,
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
        self.left = NONE;
        self.slammed = false;
        (self.pace, self.part, self.still, self.heard) = (1., 0., 0, -1);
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
    /// `ticks`: how long the other's attack keeps one busy; the motion is played as fast as that takes.
    fn react(&mut self, all: &[Fighter], doing: Doing, r: Reaction, ticks: Option<i16>) {
        self.play(all, doing, r.0);
        self.action = NONE;
        if let Some(n) = ticks {
            let frames = if r.2 == 255 { 15. } else { f32::from(r.2) };
            self.left = n.max(1) as u16;
            self.pace = (frames - 1.) / f32::from(n.max(2) - 1);
        }
    }
    /// Whether the script's frame `at` is passed in this tick.
    fn passes(&self, at: u16) -> bool {
        i32::from(at) > self.heard && at <= self.frame
    }
    /// Stunned, but able to hold what comes next.
    fn wakes(&self, all: &[Fighter]) -> bool {
        let lost = || self.from(all).script(self.motion).is_some_and(|s| s.of(op::LOST).any(|o| o.0 <= self.frame));
        self.doing == Hit && self.stun.is_some_and(|s| self.frame >= s.2) && !lost()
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
    /// What an attack now finds one in (0xAB620), from one who looks along `face`.
    fn counter(&self, all: &[Fighter], face: Vec2) -> Counter {
        let [start, active, ..] = all[self.fighter].frames(self.action);
        match self.doing {
            Grab | Hold | Land => Counter::High,
            Step if self.action == common::DASH[1] => Counter::High,
            Attack | JumpAttack | Stomp if self.frame <= start + active => Counter::Plain,
            Hit if self.stun.is_some() => Counter::Stunned,
            _ if self.face.dot(face) > 0.3 => Counter::Back,
            _ => Counter::None,
        }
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
        let hold = |n: &u16| f.action(*n).2 == state::HOLD;
        match self.doing {
            Free | Step | Land => look(&[], 10),
            Attack => {
                let ways = f.script(self.motion).into_iter().flat_map(|s| &s.2);
                let mut ways = ways.filter(|o| op::OPEN.contains(&o[1]) || o[1] == op::SHUT);
                let open = ways.clone().next().map_or(self.frame >= f.opens(self.action), |_| {
                    ways.rfind(|o| o[0] <= self.frame).is_some_and(|o| o[1] != op::SHUT)
                });
                open.then(|| look(&[], self.frame as i16)).flatten()
            }
            Jump => {
                let k = common::JUMP.iter().position(|&a| a == self.action)?;
                look(&[[9, 8, 10][k]], 10)
            }
            // (the caller has looked whether one `wakes`)
            Hit => look(&[], 10).filter(hold),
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
        self.heard = i32::from(at) - 1;
        self.since = 0;
        self.stun = None;
    }

    /// One tick of the motion and of what follows it.
    fn advance(&mut self, all: &[Fighter], toward: Vec2, danger: bool) {
        let f = self.from(all);
        let last = self.frame;
        if self.still > 0 {
            self.still -= 1;
        } else {
            self.part += self.pace;
            self.frame += self.part as u16;
            self.part = self.part.fract();
        }
        self.fresh = (self.fresh + 1).min(BLEND);
        let length = f.length(self.motion);
        if self.frame < length && self.frame != last {
            let (a, b) = (f.root(self.motion, last), f.root(self.motion, self.frame));
            self.pos += ground(self.face, b.x - a.x, b.z - a.z);
        }
        let over = if self.left == NONE {
            self.frame >= length
        } else {
            self.left = self.left.saturating_sub(1);
            self.left == 0
        };
        if self.looped() && over {
            (self.frame, self.heard) = (0, -1);
        }
        if self.doing == Attack {
            let [start, .., home] = f.frames(self.action);
            if self.frame <= if home == 0 { start } else { home } {
                self.face = toward;
            }
        }
        match self.doing {
            Jump | JumpAttack | Fall => {
                self.pos += self.drift;
                self.height += self.rise;
                let [rising, falling, keeps, takes] = self.pull;
                self.rise -= if self.rise < 0. { falling } else { rising };
                self.drift = self.drift.normalize_or_zero() * (self.drift.length() * keeps - takes).max(0.);
                if self.height <= 0. && self.rise < 0. {
                    self.height = 0.;
                    self.frame = self.frame.min(length - 1);
                    if self.doing == Fall && f.root(self.motion, self.frame).y > LOW {
                        // (thrown off balance: the motion itself has the fall)
                        self.doing = Hit;
                    } else if self.doing == Fall {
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
        (self.face, self.juggled, self.lie, self.stun) = (toward, 0, 0, None);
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
            (self.drift, self.pull) = (self.face * [0.04, 0., -0.03][k], PLAIN);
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

/// What flies, and for how long already.
#[derive(Clone, Copy)]
pub struct Puff {
    pub kind: Fx,
    pub at: Vec3,
    pub age: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fx {
    /// How hard, 0 to 2.
    Hit(u8),
    Guard,
    /// Dust: of a step, of a landing on the feet, of a body on the floor.
    Step,
    Land,
    Body,
    Splash,
}
impl Fx {
    pub fn life(self) -> u16 {
        match self {
            Fx::Hit(_) => 12,
            Fx::Guard => 9,
            Fx::Step => 50,
            Fx::Land => 80,
            Fx::Body => 100,
            Fx::Splash => 34,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready(u16),
    Play,
    /// This one goes over the edge.
    Drop(usize, u16),
    Result(u16),
}
/// In what an attack caught the other; the game's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counter {
    None,
    High,
    Plain,
    Stunned,
    Back,
}
/// A sound to play now: of a player's voice, one of the common ones, or one of the announcer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Voice(usize, u16),
    Common(u16),
    Line(u16),
}
/// What the announcer says.
mod line {
    pub const READY: u16 = 1;
    pub const FIGHT: u16 = 2;
    pub const KO: u16 = 3;
    pub const DOUBLE: u16 = 4;
    pub const TIME: u16 = 5;
    pub const DRAW: u16 = 6;
    pub const WINNER: u16 = 10;
    pub const LOSE: u16 = 11;
}

pub struct Fight {
    pub mode: Mode,
    pub players: [Player; 2],
    /// From the left of the picture to the right; it turns as the players go round each other.
    pub line: Vec2,
    pub wins: [u8; 2],
    pub phase: Phase,
    pub time: u16,
    pub rules: Rules,
    pub paused: bool,
    /// Where the pause's menu is, and whether it shows the commands.
    pub cursor: usize,
    pub list: bool,
    pub puffs: Vec<Puff>,
    pub camera: Camera,
    pub round: u16,
    pub ticks: u32,
    pub cues: Vec<Cue>,
    /// The arena's; without one the floor is flat.
    pub ground: Option<Rc<Ground>>,
    /// What to say of the last hit, for how long yet, and whose it is.
    pub word: Option<(&'static str, u8, usize)>,
    /// How long the camera shakes yet.
    pub shake: u8,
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
    /// Over the edge: `land` in the arena below.
    Drop,
    Continue,
    /// To the choice of the fighters; to the modes.
    Select,
    Leave,
}

/// How a hit sounds whose script has nothing.
const STRUCK: u16 = 3;
/// And a wall.
const SLAMMED: u16 = 5;
/// How long the last blow is slow.
const SLOW: u16 = 30;
/// So many puffs at once.
pub const PUFFS: usize = 24;

impl Fight {
    pub fn new(mode: Mode, ids: [usize; 2], rules: Rules) -> Self {
        let mut players = [Player::new(ids[0], -1.), Player::new(ids[1], 1.)];
        players.iter_mut().for_each(|p| p.hp = rules.life);
        Self {
            mode,
            players,
            rules,
            line: Vec2::X,
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 2],
            time: rules.time,
            paused: false,
            cursor: 0,
            list: false,
            puffs: vec![],
            camera: Camera::default(),
            round: 1,
            ticks: 0,
            cues: vec![],
            ground: None,
            word: None,
            shake: 0,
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
    /// The clock has run out.
    pub fn over(&self) -> bool {
        self.time == 0 && self.rules.time > 0 && self.mode != Mode::Practice
    }
    pub fn finished(&self) -> bool {
        self.wins.iter().any(|&w| w >= self.rules.rounds)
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
        if a.doing == Attack && a.struck != 0 && a.frame == f.opens(a.action) {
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
                self.ready(i);
            }
            return 0;
        }
        if self.think[i] > 0 {
            self.think[i] -= 1;
            return self.cpu[i];
        }
        let r = self.random(100);
        self.think[i] = [22, 8, 2][usize::from(self.rules.skill.min(2))] + (r % 13) as u8;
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
        let stunned = a.wakes(all);
        if (a.doing != Free && !stunned) || b.doing == Win || b.hp == 0 {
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
                self.ready(i);
            }
        } else if !attacked && !stunned && (gap < 1.6 || (gap < 2.4 && r > 80)) && r >= 35 {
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
                self.ready(i);
            }
        }
        self.cpu[i]
    }

    /// What a new action needs of the two: attacks go towards the other.
    fn ready(&mut self, i: usize) {
        let toward = (self.players[1 - i].pos - self.players[i].pos).normalize_or(self.line);
        let p = &mut self.players[i];
        p.face = toward;
    }

    /// What the scripts have for this tick: sounds, a throw's damages, and more.
    fn script(&mut self, all: &[Fighter], i: usize) {
        let p = &self.players[i];
        if let Some(script) = p.from(all).script(p.motion).filter(|_| p.doing != Win) {
            for &[_, id] in script.1.iter().filter(|s| p.passes(s[0])) {
                match id {
                    0..0x100 => self.cues.push(Cue::Common(id)),
                    0x1000..0x2500 => self.cues.push(Cue::Voice(p.fighter, id & 0xff)),
                    _ => {}
                }
            }
            if script.of(op::SHAKE).any(|o| p.passes(o.0)) {
                self.shake = SHAKE;
            }
            let still = script.of(op::STILL).filter(|o| p.passes(o.0)).map(|o| o.1).max();
            self.players[i].still = still.unwrap_or(p.still);
        }
        let p = &mut self.players[i];
        let due: u16 = p.owed.iter().filter(|o| p.passes(o.1)).map(|o| o.0).sum();
        p.heard = p.frame.into();
        if due > 0 {
            self.hurt(i, due);
            self.puff(hit(due), self.players[i].bones(all)[0].1);
        }
    }

    fn puff(&mut self, kind: Fx, at: Vec3) {
        // (the oldest makes room)
        if self.puffs.len() >= PUFFS {
            self.puffs.remove(0);
        }
        self.puffs.push(Puff { kind, at, age: 0 });
    }
    /// Dust where player i stands, or water.
    fn dust(&mut self, i: usize, kind: Fx) {
        let p = &self.players[i];
        let wet = self.ground.as_ref().is_some_and(|g| g.water(p.pos));
        self.puff(if wet { Fx::Splash } else { kind }, Vec3::new(p.pos.x, p.floor, p.pos.y));
    }

    /// Player i was carried by `way` into a wall.
    fn slam(&mut self, all: &[Fighter], i: usize, stop: Stop, way: Vec2) {
        let p = &self.players[i];
        let g = &all[p.fighter];
        let flies = p.doing == Fall || (p.doing == Hit && p.left == NONE);
        let hard = -way.dot(stop.out);
        if !flies || p.slammed || hard < 0.012 || self.phase != Phase::Play {
            return;
        }
        let behind = usize::from(p.face.dot(stop.out) < 0.);
        let over = p.hp > 0 && stop.edge() && self.ground.as_ref().is_some_and(|g| g.falls.is_some());
        if !over && !stop.hard() {
            return;
        }
        let list = if over { common::EDGE } else { [common::WALL, common::WALL_AIR][usize::from(p.height > 0.3)] };
        let Some(r) = g.reaction(list[behind]).filter(|r| g.has(r.0)) else { return };
        let at = p.bones(all)[1].1;
        let hips = p.from(all).root(p.motion, p.frame).y + p.height;
        let p = &mut self.players[i];
        p.react(all, Fall, r, None);
        p.slammed = true;
        p.face = if behind == 1 { -stop.out } else { stop.out };
        p.height = (hips - g.root(r.0, 0).y).max(0.);
        (p.rise, p.drift, p.pull) = (0., Vec2::ZERO, PLAIN);
        self.shake = SHAKE;
        if over {
            (p.rise, p.drift) = (0.06, stop.out * -0.055);
            self.phase = Phase::Drop(i, 0);
        } else {
            // (a glancing one hurts less)
            self.hurt(i, if hard < 0.6 * way.length() { 5 } else { 10 });
            self.puff(Fx::Land, at);
            self.cues.push(Cue::Common(SLAMMED));
        }
    }

    fn space(&mut self, all: &[Fighter]) {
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
        let keep = |p: Vec2, from: Vec2| {
            self.ground.as_ref().map_or_else(|| (p.clamp_length_max(RADIUS), None), |g| g.keep(from, p))
        };
        let back = |p: Vec2, from: Vec2| keep(p, from).0 - p;
        let stops = [&*a, &*b].map(|p| keep(p.pos, p.stood).1.map(|s| (s, p.pos - p.stood)));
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
        for (i, stop) in stops.into_iter().enumerate() {
            if let Some((stop, way)) = stop {
                self.slam(all, i, stop, way);
            }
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
        let scale = match self.players[1 - i].counter(all, self.players[i].face) {
            Counter::High => 1.5,
            Counter::Plain => 1.25,
            _ => 1.,
        };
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
        (b.left, b.pace, b.part, b.still, b.heard, b.stun) = (NONE, 1., 0., 0, -1, None);
        // the victim's script has when each part of the damage is felt; what it has no frame for comes with the last
        let mut frames: Vec<u16> = f.script(victim).into_iter().flat_map(|s| s.of(op::HURT)).map(|o| o.0).collect();
        frames.truncate(pair.damage.len());
        let last = frames.last().copied().unwrap_or(f.length(victim).saturating_sub(1));
        let frames = frames.into_iter().chain(std::iter::repeat(last));
        b.owed = pair.damage.iter().map(|&d| scaled(d, scale)).zip(frames).collect();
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
                        self.cues.push(Cue::Common(STRUCK));
                        self.puff(Fx::Hit(1), hips);
                        if act != NONE && g.has(g.action(act).0) {
                            self.players[1 - i].act(all, Down, act);
                        }
                        event = Event::Hit(1 - i);
                    }
                }
                _ => {}
            }
        }
        self.space(all);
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
            && f.script(a.motion).is_none_or(|s| {
                let [from, to] = op::CATCH.map(|o| s.of(o).next());
                from.is_none_or(|o| o.0 <= a.frame) && to.is_none_or(|o| a.frame <= o.0)
            })
            && let Some(n) = caught(g, b.action, attack.hold)
        {
            self.players[j].face = -a.face;
            if self.throw(all, j, n) {
                self.word = Some(("HOLD", 60, j));
                return Event::Hit(1 - j);
            }
        }
        let reaction = |k: usize| g.reaction(*attack.reactions.get(k)?);
        // how long the attacker is busy yet
        let [_, active, recovery, ..] = f.frames(a.action);
        let busy = |k: usize| (active + recovery) as i16 - 1 - attack.less[k];
        let guards = b.guarding() || b.doing == Blocked;
        let low = b.crouching() || (b.doing == Blocked && b.low);
        if guards && behind == 0 {
            let k = react::GUARD + if low { react::CROUCH } else { 0 };
            if let Some(r) = reaction(k).filter(|r| r.1 == state::GUARD) {
                let p = &mut self.players[j];
                p.react(all, Blocked, r, Some(busy(0)));
                (p.low, p.face) = (low, -a.face);
                self.puff(Fx::Guard, at);
                self.players[1 - j].struck |= bit;
                return none;
            }
        }
        let kind = b.counter(all, a.face);
        let counter = matches!(kind, Counter::High | Counter::Plain);
        let air = b.airborne() || b.height > 0.1;
        let first = if air {
            react::AIR
        } else {
            behind + if low { react::CROUCH } else { react::STAND } + if counter { react::COUNTER } else { 0 }
        };
        let Some(mut r) = reaction(first) else { return none };
        self.players[1 - j].struck |= bit;
        if counter {
            self.word = Some((if kind == Counter::Plain { "COUNTER" } else { "HI COUNTER" }, 60, 1 - j));
        }
        let scale = match (air, kind) {
            (true, _) if b.juggled > 0 => match b.began {
                Counter::High => 0.75,
                Counter::Plain => 0.625,
                _ => 0.5,
            },
            (true, _) => {
                if counter {
                    1.5
                } else {
                    1.25
                }
            }
            (_, Counter::Stunned) => {
                if b.stun.is_some_and(|s| s.1) {
                    0.6
                } else {
                    0.5
                }
            }
            (_, Counter::High) => 1.5,
            (_, Counter::Plain | Counter::Back) => 1.25,
            _ => {
                if low || behind == 1 {
                    1.25
                } else {
                    1.
                }
            }
        };
        let damage = scaled(attack.damage, scale);
        self.hurt(j, damage);
        let sound = |k: usize| f.script(a.motion)?.of(op::SOUND[k]).last();
        self.cues.push(Cue::Common(sound(counter.into()).or_else(|| sound(0)).map_or(STRUCK, |o| o.1)));
        // the last blow throws off the feet, and too many in one stun
        let falls = |r: &Reaction| r.3 != 255 || g.root(r.0, g.length(r.0) - 1).y < LOW;
        let (sum, high) = b.stun.map_or((0, kind == Counter::High), |s| (s.0, s.1));
        let sum = sum + damage;
        if (self.players[j].hp == 0 || (r.1 == state::STUN && sum >= STUNNED[usize::from(high)]))
            && !falls(&r)
            && let Some(other) = reaction(react::AIR)
        {
            r = other;
        }
        if !g.has(r.0) {
            return none;
        }
        let p = &mut self.players[j];
        // (light ones last as the attack says; stuns, spins and falls as their motions do)
        let light = r.1 == state::FALL && first < react::AIR && attack.reactions[first] < 0x40fa && r.3 == 255;
        p.react(all, Hit, r, light.then(|| busy(1) + if counter { 3 } else { 0 }));
        p.stun = (r.1 == state::STUN).then_some((sum, high, if r.2 == 255 { 7 } else { r.2.into() }));
        p.face = if behind == 1 { a.face } else { -a.face };
        let start = g.root(r.0, 0).y;
        let hips = b.from(all).root(b.motion, b.frame).y;
        // (some motions lie from their first frame: a launch lifts them)
        if air || start < LOW || r.3 != 255 {
            let launch = g.common.launches.get(usize::from(r.3)).copied().unwrap_or((0x2000, 0.075, 0));
            // the way it was hit turns the launch
            let (turn, more) = match (attack.turns, air) {
                (0 | 1, true) => (-10., 1.),
                (0, _) if low && counter => (7., 1.2),
                (0, _) if low || counter => (5., 1.15),
                (0, _) if behind == 1 => (1., 1.1),
                _ => (0., 1.),
            };
            let angle = launch.0 as f32 / 65536. * std::f32::consts::TAU + f32::to_radians(turn);
            let speed = launch.1 * more * g.weight;
            p.pull = g.common.gravities.get(launch.2).copied().filter(|p| p[1] > 0.).unwrap_or(PLAIN);
            p.doing = Fall;
            p.height = (b.height + hips - start).max(0.);
            (p.rise, p.drift) = (speed * angle.sin(), a.face * speed * angle.cos());
            if p.juggled == 0 {
                p.began = kind;
            }
            p.juggled += 1;
        }
        self.puff(hit(damage), at);
        // some go on by themselves when they hit
        if attack.next != NONE && f.has(f.action(attack.next).0) {
            self.players[1 - j].start(all, attack.next);
        }
        Event::Hit(j)
    }

    fn next_round(&mut self) {
        let mut next = Self::new(self.mode, [self.players[0].fighter, self.players[1].fighter], self.rules);
        next.wins = self.wins;
        next.round = self.round.saturating_add(1);
        next.seed = self.seed;
        let ground = self.ground.take();
        *self = next;
        if let Some(g) = ground {
            self.stand(g);
        }
    }

    /// After `Event::Drop`: the one who fell lies in the arena below, the other comes after them.
    pub fn land(&mut self, all: &[Fighter], g: Rc<Ground>, damage: u16) {
        let Phase::Drop(i, _) = self.phase else { return };
        self.phase = Phase::Play;
        let line = g.line;
        for (k, along, height) in [(i, 0., 2.2), (1 - i, 1.9, 4.)] {
            let p = &mut self.players[k];
            p.pos = g.keep(g.start, g.start + line * along).0;
            (p.stood, p.floor) = (p.pos, g.height(p.pos));
            (p.rise, p.drift, p.pull) = (0., Vec2::ZERO, PLAIN);
            p.face = if k == i { line } else { -line };
            if k == i {
                if let Some(r) = all[p.fighter].reaction(common::FELL).filter(|r| all[p.fighter].has(r.0)) {
                    p.react(all, Fall, r, None);
                }
                // (nobody is beaten by a fall)
                p.hp = p.hp.saturating_sub(damage).max(1);
            } else {
                p.act(all, Jump, common::JUMP[1]);
                p.frame = all[p.fighter].length(p.motion) / 2;
                p.heard = p.frame.into();
            }
            (p.was, p.height) = (None, height);
        }
        self.line = line;
        self.puffs.clear();
        self.camera.cut();
        self.ground = Some(g);
    }
    /// How dark the picture is on the way down.
    pub fn dark(&self) -> f32 {
        if let Phase::Drop(_, n) = self.phase { ((f32::from(n) - 45.) / 20.).clamp(0., 1.) } else { 0. }
    }

    /// The camera's next tick.
    fn film(&mut self, all: &[Fighter]) {
        let ground = self.ground.as_deref();
        let [a, b] = &self.players;
        let mid = (a.pos + b.pos) * 0.5;
        let floor = ground.map_or(0., |g| g.height(mid));
        let head = |p: &Player| p.bones(all)[1].1.y;
        let mut s = Shot {
            at: [a.pos, b.pos],
            line: self.line,
            floor,
            top: head(a).max(head(b)) - floor,
            turn: 0.,
            zoom: 1.,
            high: 0.,
        };
        match self.phase {
            // comes down to them
            Phase::Ready(n) => {
                let far = 0.5 - 0.5 * (std::f32::consts::PI * f32::from(n) / f32::from(READY)).cos();
                (s.turn, s.zoom, s.high) = (0.8 * far, 1. + 0.6 * far, 1.2 * far);
            }
            // stays at the edge and looks after who falls
            Phase::Drop(i, n) if n > 0 => {
                let p = &self.players[i];
                let hips = p.bones(all)[2].1;
                self.camera.target += (hips - self.camera.target) * 0.2;
                return;
            }
            Phase::Result(n) if n >= 50 => {
                if let Some(w) = self.winner().map(|i| &self.players[i]).filter(|p| p.doing == Win) {
                    // in front of the winner, a little to the side
                    let from = w.face.perp();
                    (s.at, s.line, s.turn, s.zoom) = ([w.pos; 2], -from, 0.35, 0.75);
                    s.floor = w.floor;
                    s.top = head(w) - w.floor;
                    if w.frame == 0 {
                        self.camera.cut();
                    }
                }
            }
            Phase::Result(_) => (s.zoom, s.high) = (0.8, -0.35),
            _ if a.doing == Throw || b.doing == Throw => (s.turn, s.zoom) = (0.5, 0.85),
            _ => {}
        }
        self.camera.follow(&s, ground);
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
        if self.mode == Mode::Demo {
            if !input.keys.is_empty() {
                return Event::Leave;
            }
        } else if self.paused {
            return self.pause(input);
        } else if matches!(self.phase, Phase::Result(45..)) && self.finished() {
            match (key(Key::Start), key(Key::Back)) {
                (true, _) => return Event::Continue,
                (_, true) => return Event::Select,
                _ => {}
            }
        } else if input.blurred || key(Key::Start) || key(Key::Back) {
            (self.paused, self.cursor, self.list) = (true, 0, false);
            return Event::None;
        }
        let event = self.step(all, input);
        self.film(all);
        event
    }

    fn pause(&mut self, input: &Input) -> Event {
        for &(_, key) in &input.keys {
            match key {
                _ if self.list => self.list = false,
                Key::Back => self.paused = false,
                Key::Up | Key::Down => {
                    self.cursor = (self.cursor + if key == Key::Up { PAUSE - 1 } else { 1 }) % PAUSE;
                }
                Key::Start | Key::Button(2 | 3) => match self.cursor {
                    0 => self.paused = false,
                    1 => self.list = true,
                    2 => return Event::Select,
                    _ => return Event::Leave,
                },
                _ => {}
            }
        }
        Event::None
    }

    fn step(&mut self, all: &[Fighter], input: &Input) -> Event {
        self.ticks = self.ticks.wrapping_add(1);
        // the last blow is seen at half the speed
        if matches!(self.phase, Phase::Result(1..SLOW)) && self.ticks.is_multiple_of(2) && !self.over() {
            return Event::None;
        }
        self.puffs.retain_mut(|p| {
            p.age += 1;
            p.age < p.kind.life()
        });
        self.shake = self.shake.saturating_sub(1);
        self.word = self.word.filter(|w| w.1 > 1).map(|w| (w.0, w.1 - 1, w.2));
        let playing = match self.phase {
            Phase::Ready(n) => {
                self.phase = if n <= 1 { Phase::Play } else { Phase::Ready(n - 1) };
                match n {
                    READY => self.cues.push(Cue::Line(line::READY)),
                    28 => self.cues.push(Cue::Line(line::FIGHT)),
                    _ => {}
                }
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
                let ko = self.players.iter().filter(|p| p.hp == 0).count();
                let alone = self.mode == Mode::Solo || self.mode.ladder();
                match (n, self.winner()) {
                    (0, _) => self.cues.push(Cue::Line([line::TIME, line::KO, line::DOUBLE][ko])),
                    (90, None) if ko == 0 => self.cues.push(Cue::Line(line::DRAW)),
                    (90, Some(1)) if alone && self.finished() => self.cues.push(Cue::Line(line::LOSE)),
                    (90, Some(_)) if self.finished() => self.cues.push(Cue::Line(line::WINNER)),
                    _ => {}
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
            Phase::Drop(i, n) => {
                let p = &mut self.players[i];
                p.pos += p.drift;
                p.height += p.rise;
                p.rise -= p.pull[0];
                p.frame = (p.frame + 1).min(all[p.fighter].length(p.motion) - 1);
                p.fresh = (p.fresh + 1).min(BLEND);
                self.script(all, i);
                let toward = (self.players[i].pos - self.players[1 - i].pos).normalize_or(self.line);
                self.players[1 - i].read(0, true);
                self.players[1 - i].advance(all, toward, false);
                self.phase = Phase::Drop(i, n + 1);
                return if n >= 66 { Event::Drop } else { Event::None };
            }
        };
        let mut pads = [input.pads[0], input.pads[1]];
        if !playing {
            pads = [0; 2];
        }
        if playing {
            if matches!(self.mode, Mode::Demo | Mode::Watch) {
                pads[0] = self.ai(all, 0);
            }
            match self.mode {
                Mode::Practice => pads[1] = 0,
                Mode::Versus => {}
                _ => pads[1] = self.ai(all, 1),
            }
        }
        let between = self.players[1].pos - self.players[0].pos;
        let toward = between.normalize_or(self.line);
        let ways = [toward, -toward];
        for i in 0..2 {
            let right = ways[i].dot(self.line) > 0.;
            self.players[i].read(pads[i], right);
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
                && (a.doing != Hit || a.wakes(all))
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
            let (was, fast) = (p.doing, p.rise);
            p.advance(all, ways[i], danger);
            let dust = match (was, p.doing) {
                (Fall, Down | Hit) => Some(Fx::Body),
                (Jump | JumpAttack, Land) => Some(Fx::Land),
                (_, Step) if p.frame == 4 => Some(Fx::Step),
                _ => None,
            };
            if let Some(kind) = dust {
                self.dust(i, kind);
                if fast < -0.11 {
                    self.shake = SHAKE;
                }
            }
            let p = &mut self.players[i];
            p.chain = p.chain.saturating_sub(1);
            if p.chain == 0 {
                p.combo = 0;
            }
            self.script(all, i);
        }
        if !playing {
            self.space(all);
            return Event::None;
        }
        let event = self.contact(all);
        // (the raid's fire)
        if self.mode != Mode::Practice
            && self.ground.as_ref().is_some_and(|g| g.drain > 0 && self.ticks.is_multiple_of(g.drain))
        {
            self.players.iter_mut().filter(|p| p.hp > 1).for_each(|p| p.hp -= 1);
        }
        if self.mode == Mode::Practice {
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet > 120 {
                self.players[1].hp = self.rules.life;
            }
        } else {
            self.time = self.time.saturating_sub(1);
            if self.over() || self.players.iter().any(|p| p.hp == 0) {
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

/// How a hit of this damage flashes.
fn hit(damage: u16) -> Fx {
    Fx::Hit(u8::from(damage >= 18) + u8::from(damage >= 30))
}

/// Damage as the game rounds it.
fn scaled(damage: u16, scale: f32) -> u16 {
    (f32::from(damage) * (scale + 0.0001)) as u16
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
