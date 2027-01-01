//! 60 Hz matches of two to four. All are resolved against the same positions, so attacks can trade.
//!
//! The disc says what a command starts, when and with which limb it hits, for how much, how each opponent reacts, what
//! a throw or a hold does, how far everything carries and how long it lasts, how hard counters and juggles hit, how
//! one is launched and falls. Estimated here: jumps, lying and getting up, the guard while walking back.
pub mod guest;

use crate::{
    camera::{Camera, Shot},
    commands::{self, AHEAD, BACK, DOWN, F, K, Now, P, Ring, UP, Way},
    data::{Bones, Fighter, Keys, Look, NONE, Paired, Reaction, Show, Stomp, Walled, ground, op, react, state},
    ground::{DEBRIS, Ground, LETTER, PANE, PANEL, Stop},
};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use kumite_sdk::{Input, Key, button};
use std::{collections::VecDeque, f32::consts::PI, sync::Arc};

pub const CLOCK: u16 = 60 * 60;
pub const LIFE: u16 = 240;
const READY: u16 = 90;
/// Without an arena.
pub const RADIUS: f32 = 5.;
/// How far two get from each other; if there are more of them.
const FAR: [f32; 2] = [4.6, 7.];
/// Two whose bodies touch (0x9AFB0): how much of their way into each other is left, what drives them apart in a tick, at
/// a distance of one, and its limit.
const SHOVE: f32 = 0.26;
const APART: [f32; 2] = [0.0003, 0.005];
/// Farther than this from hips to hips, bodies do not touch.
const TOUCH: f32 = 1.6;
/// The kind of a launch (`Common::gravities`) that jumps fall like.
const PLAIN: [f32; 4] = [0.006, 0.006, 1., 0.];
/// Who hangs in the air, and how high they wait there to leap down.
const HANGS: [f32; 4] = [0., 0., 1., 0.];
const AWAIT: f32 = 200.;
/// A jump (0x32F9E0): the frame it leaves the floor, its ticks in the air, and how far ahead, up and back go.
const OFF: u16 = 8;
const AIR: f32 = 28.;
const AWAY: [f32; 3] = [1.35, 0., -1.3];
/// What a long fall takes from the speed up in a tick, and how fast it gets.
const DEEP: f32 = 0.003;
const FAST: f32 = -0.35;
/// The fall down the tower, in ticks as the game has it: the picture cuts from its burst window to the street, they are
/// past the sign, and the camera is down there.
const CUT: u16 = 77;
const LAST: u16 = 166;
const SEEN: u16 = 215;
/// They hit the sign, and tumble from then on.
const TUMBLES: u16 = 102;
/// Where they are at a tick of it: faster and faster, then as fast as the air lets them.
fn sunk(t: u16) -> Vec3 {
    if t < CUT {
        let t = f32::from(t);
        Vec3::new(-2.1, 3.2, -20.3) + Vec3::new(-0.023, -0.333 - 0.0024 * t, -0.365) * t
    } else {
        Vec3::new(-0.35, -31.2 - 0.3 * f32::from(t - CUT), -32.6)
    }
}
/// How high the last of it begins, and where the next one comes from as they hit the floor.
const NEXT: f32 = 9.;
const LOW_AIR: f32 = 4.5;
/// How many ticks that takes.
const DOWN_IN: u16 = 22;
/// The frame of `common::LEAP` that leaves the floor, and how: up, ahead.
const LEAPS: u16 = 20;
const LEAP: [f32; 2] = [0.11, 0.075];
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
/// The buttons for the partner. How long who leaves is seen, until one can change again, and until a waiting one gets a
/// point of life back.
const TAG: u16 = 1 | 2 | 4;
const GOES: u16 = 45;
const AGAIN: u16 = 90;
const BREATH: u32 = 12;
/// The frame of the dash from which it turns into the run: its way is done.
const DASHED: u16 = 11;
/// A run ends this near the other.
const CLOSE: f32 = 1.;
/// How far away an attack reaches one who lies.
const STAMP: f32 = 1.4;
/// The computer by its skill. Of 100: how often it holds an attack it sees, goes on with a string that hit, and strikes
/// who cannot help it; and in how many ticks it sees either.
const HOLDS: [usize; 3] = [8, 25, 40];
const STRINGS: [usize; 3] = [55, 85, 100];
const TAKES: [usize; 3] = [35, 75, 95];
const SEES: [u8; 3] = [20, 8, 3];

/// Actions every fighter has under the same number.
mod common {
    pub const STANCE: u16 = 0;
    /// What an action leads to that ends this way: a stance to stay in (Jann Lee's, after his hops).
    pub const SETTLES: (u8, u16) = (198, 0x102);
    pub const WALK: [u16; 2] = [1, 2];
    pub const DASH: [u16; 2] = [3, 4];
    pub const RUN: u16 = 5;
    pub const STOP: u16 = 6;
    pub const CROUCH: [u16; 3] = [0xa, 0xb, 0xc];
    pub const SIDE: [u16; 2] = [0x30, 0x31];
    /// Ahead, up, back.
    pub const JUMP: [u16; 3] = [0x36, 0x37, 0x3e];
    pub const LAND: u16 = 0x40;
    /// Over an edge after the other, and down there.
    pub const LEAP: u16 = 0x39;
    pub const LEAPT: u16 = 0x42;
    pub const RISE: std::ops::Range<u16> = 0x46..0x4e;
    pub const LIE: std::ops::Range<u16> = 0x6e..0x70;
    pub const GUARD: [u16; 2] = [0xd0, 0xd1];
    /// Reactions, with the back to the wall and with the face: thrown at it standing, in the air, at something soft;
    /// over an edge; and the end of a long fall.
    pub const WALL: [u16; 2] = [0x426b, 0x426c];
    pub const WALL_AIR: [u16; 2] = [0x427b, 0x427c];
    /// Any wall near those who are hit on their feet: they stay up longer.
    pub const LEAN: [u16; 2] = [0x426d, 0x426e];
    /// Any wall one flies along rather than at.
    pub const SLANT: [u16; 2] = [0x427d, 0x427e];
    pub const SLANT_AIR: [u16; 2] = [0x427f, 0x4280];
    /// At a wall that gives way, and at something that stands by itself.
    pub const SOFT: [u16; 2] = [0x429b, 0x429c];
    pub const SOFT_AIR: [u16; 2] = [0x429d, 0x429e];
    pub const THING: [u16; 2] = [0x4281, 0x4282];
    pub const THING_AIR: [u16; 2] = [0x4284, 0x4283];
    pub const EDGE: [u16; 2] = [0x4246, 0x4247];
    pub const FELL: u16 = 0x4251;
    /// The falls most attacks lead to, of one who stands and in the air: every fighter has their motions.
    pub const FALLS: [u16; 2] = [0x4198, 0x41d5];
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
    /// Two against two, and everybody against everybody.
    Teams,
    Free,
    /// One of two fights and the other waits, until they change places; one after the other, up to five on a side.
    Tag,
    Team,
    Watch,
    Practice,
    /// What the title shows when nobody plays.
    Demo,
}
impl Mode {
    pub fn ladder(self) -> bool {
        matches!(self, Mode::Story | Mode::Attack | Mode::Survival)
    }
    /// Others wait for their turn.
    pub fn bench(self) -> bool {
        matches!(self, Mode::Tag | Mode::Team)
    }
    /// Where player i of `n` starts, from the middle: the first two face each other along `line`.
    fn place(self, i: usize, n: usize, line: Vec2) -> Vec2 {
        let side = if i.is_multiple_of(2) { -1. } else { 1. };
        match self {
            _ if n == 2 => line * side,
            // (partners beside each other)
            Mode::Teams => line * side + line.perp() * if i < 2 { 0.7 } else { -0.7 },
            _ if i < 2 => line * side * 1.3,
            _ => line.perp() * side * 1.3,
        }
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

/// Where the head looks: its turns in the world, those of the chest then (yaw, pitch), and which way round it went to
/// somebody behind.
#[derive(Clone, Copy, Default)]
struct Gaze {
    yaw: f32,
    pitch: f32,
    roll: f32,
    chest: [f32; 2],
    side: f32,
    /// The motion does not have the head.
    on: bool,
    /// The eyes' yaw and pitch on it.
    eyes: [[f32; 2]; 2],
}
impl Gaze {
    fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(self.roll)
    }
    /// As the motion turns the head.
    fn of(head: Quat, chest: [f32; 2]) -> Self {
        let (x, y, z) = (head * Vec3::X, head * Vec3::Y, head * Vec3::Z);
        let g = Self {
            yaw: z.x.atan2(z.z),
            pitch: (-z.y).atan2(z.x.hypot(z.z)),
            roll: x.y.atan2(y.y),
            chest,
            ..Self::default()
        };
        // (upside down)
        if y.y < 0. { Self { yaw: g.yaw + PI, pitch: PI - g.pitch, roll: g.roll + PI, ..g } } else { g }
    }
}
/// An angle from -PI to PI.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(2. * PI) - PI
}

/// Somebody who waits for their turn: whose choice they are, their life, and how much of it can come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub pick: usize,
    pub fighter: usize,
    pub hp: u16,
    pub rest: u16,
}
#[derive(Clone)]
pub struct Player {
    /// Which of the chosen fighters they are.
    pub pick: usize,
    /// How much of the life can come back while they wait.
    pub rest: u16,
    /// Who fights on the same side has the same.
    pub team: usize,
    /// The one of the others they face, and who hit them last.
    pub foe: usize,
    by: usize,
    /// Beaten, and left behind in the arena above.
    pub gone: bool,
    gaze: Option<Gaze>,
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
    /// How their next hit and counter hit sound, and whether the last they took was one.
    blow: [u16; 2],
    countered: bool,
    /// In a critical stun: its damage so far, whether a high counter began it, from which frame a hold gets out.
    stun: Option<(u16, bool, u16)>,
    /// How the juggle began.
    began: Counter,
    /// Ticks since the last command: presses before it are done with.
    since: i16,
    ring: Ring,
    /// They look to the right of the picture.
    right: bool,
    /// Buttons of the last ticks not in the ring yet, to take two for one press.
    wait: (u8, u8),
    /// Hits of this motion that met something, one bit each.
    struck: u32,
    juggled: i32,
    /// Damages still to come of a throw: how much, at which frame.
    owed: Vec<(u16, u16)>,
    /// The arena's thing they are thrown against.
    against: Option<usize>,
    lie: u16,
    /// How fast they are driven out of another's body.
    out: f32,
    /// The last place that was on the floor.
    stood: Vec2,
    /// How many ticks a hit or guard lasts yet (NONE: as long as its motion).
    left: u16,
    /// Guarded crouching.
    low: bool,
    /// Thrown at a wall already.
    slammed: bool,
    /// They have leaned at a wall since they were last free, or were thrown.
    leaned: bool,
    /// The motion is played with left and right changed: after many moves the other foot is ahead.
    mirrored: bool,
    /// They stood with the other foot ahead when it began.
    other: bool,
    /// The computer has made up its mind whether this attack goes on.
    strung: bool,
    /// Where the last blow met them.
    met: Vec2,
    /// Whose file the motion is from, when it is not their own: who throws has the victim's motions too.
    lent: Option<usize>,
    pub mood: Mood,
}

/// How much is seen of each shape of the brows and of the mouth, by the numbers the tracks have for them; 0: at rest.
pub type Shapes = [[f32; 24]; 2];
const fn at_rest() -> Shapes {
    let mut one = [0.; 24];
    one[0] = 1.;
    [one; 2]
}
pub const REST: Shapes = at_rest();
/// What somebody's face does.
#[derive(Clone)]
pub struct Mood {
    pub now: Shapes,
    from: Shapes,
    /// Whose track, which, and at which key of each half, since how many ticks.
    track: Option<(usize, usize)>,
    at: [(usize, u16); 2],
    /// Until they blink.
    idle: u32,
}
impl Mood {
    const BLINK: usize = 7;
    pub fn new(idle: u32) -> Self {
        Self { now: REST, from: REST, track: None, at: [(0, 0); 2], idle }
    }
    pub fn start(&mut self, who: usize, track: usize) {
        (self.from, self.track, self.at) = (self.now, Some((who, track)), [(0, 0); 2]);
    }
    /// The next tick: from key to key, straight. `seed`: when they blink next.
    fn act(&mut self, all: &[Fighter], seed: u32) {
        let Some(keys) = self.track.and_then(|(who, n)| all[who].mood(n)) else {
            self.track = None;
            self.idle = self.idle.saturating_sub(1);
            if self.idle == 0 {
                self.idle = 60 + seed * 37 % 180;
                self.start(0, Self::BLINK);
            }
            return;
        };
        if self.play(keys) {
            self.track = None;
        }
    }
    /// Goes on with a track; whether it is over.
    pub fn play(&mut self, keys: &Keys) -> bool {
        let mut done = true;
        for (half, keys) in keys.iter().enumerate() {
            let (key, age) = &mut self.at[half];
            let Some(&(shape, ticks, much)) = keys.get(*key).filter(|k| k.1 > 0) else { continue };
            done = false;
            *age += 1;
            let part = f32::from(*age) / f32::from(ticks);
            // (the last tick exactly there)
            for (k, (now, from)) in self.now[half].iter_mut().zip(&self.from[half]).enumerate() {
                let to = if k == usize::from(shape) { much } else { 0. };
                *now = if *age >= ticks { to } else { from + (to - from) * part };
            }
            if *age >= ticks {
                (*key, *age, self.from[half]) = (*key + 1, 0, self.now[half]);
            }
        }
        done
    }
}

impl Player {
    /// The next tick of the face.
    fn grimace(&mut self, all: &[Fighter], ticks: u32) {
        // (a hit's face goes when they are free again)
        if self.mood.track.is_none() && self.doing == Free && self.mood.now != REST {
            self.mood.start(self.fighter, 0);
        }
        self.mood.act(all, ticks.wrapping_add(self.pick as u32));
    }
}

/// Bones above `pos` with left and right changed: those of the other side, as a mirror across `face` shows them.
pub fn mirrored(b: &Bones, pos: Vec2, face: Vec2) -> Bones {
    const OTHER: [usize; 17] = [0, 1, 2, 9, 10, 11, 12, 13, 14, 3, 4, 5, 6, 7, 8, 16, 15];
    let turn = Quat::from_rotation_y(face.x.atan2(face.y));
    let (back, at) = (turn.inverse(), Vec3::new(pos.x, 0., pos.y));
    OTHER.map(|k| {
        let (q, o) = (back * b[k].0, back * (b[k].1 - at));
        (turn * Quat::from_xyzw(q.x, -q.y, -q.z, q.w), turn * (o * Vec3::new(-1., 1., 1.)) + at)
    })
}

impl Player {
    fn new(i: usize, team: usize, fighter: usize, pos: Vec2) -> Self {
        Self {
            pick: i,
            mood: Mood::new(40 + 50 * i as u32),
            rest: LIFE,
            team,
            foe: i ^ 1,
            by: i ^ 1,
            gone: false,
            gaze: None,
            fighter,
            pos,
            height: 0.,
            floor: 0.,
            face: -pos.normalize_or(Vec2::X),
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
            blow: [0, 5],
            countered: false,
            stun: None,
            began: Counter::None,
            since: 0,
            ring: Ring::default(),
            right: pos.x < 0.,
            wait: (0, 0),
            struck: 0,
            juggled: 0,
            owed: vec![],
            against: None,
            lie: 0,
            out: 0.,
            stood: pos,
            left: NONE,
            low: false,
            slammed: false,
            leaned: false,
            mirrored: false,
            other: false,
            strung: false,
            met: pos,
            lent: None,
        }
    }
    /// They fall all the way down the tower.
    fn sinks(&self) -> bool {
        self.doing == Fall && self.pull[1] == 0.
    }
    /// A tick of a fall without a floor.
    fn fly(&mut self, all: &[Fighter], pull: f32) {
        self.pos += self.drift;
        self.height += self.rise;
        self.rise = (self.rise - pull).max(FAST);
        self.frame = (self.frame + 1).min(self.from(all).length(self.motion) - 1);
        self.fresh = (self.fresh + 1).min(BLEND);
    }
    /// Who has this motion.
    pub fn from<'a>(&self, all: &'a [Fighter]) -> &'a Fighter {
        &all[self.lent.unwrap_or(self.fighter)]
    }
    pub fn bones(&self, all: &[Fighter]) -> Bones {
        let sizes = &all[self.fighter].skeleton;
        let bones = self.from(all).bones(sizes, self.motion, self.frame, self.pos, self.floor + self.height, self.face);
        if self.turned(all) { mirrored(&bones, self.pos, self.face) } else { bones }
    }
    /// Whether left and right have changed places now.
    fn turned(&self, all: &[Fighter]) -> bool {
        self.mirrored != self.from(all).changed(self.motion, op::TURN, self.frame)
    }
    /// Whether the next motion begins with the other foot ahead.
    fn foot(&self, all: &[Fighter]) -> bool {
        self.other != self.from(all).changed(self.motion, op::FOOT, self.frame)
    }
    /// How they stand when `motion` of theirs begins now, and whether it has left and right changed (0x8A5AC .. 0x8A6D1).
    fn side(&self, all: &[Fighter], motion: u16) -> (bool, bool) {
        let stays = |k: usize| all[self.fighter].script(motion).is_some_and(|s| s.of(op::STAYS[k]).next().is_some());
        let (foot, now) = (self.foot(all), self.turned(all));
        if stays(1) { (now, now) } else { (foot, if stays(0) { now } else { foot }) }
    }
    /// The motion they are in begins with this side.
    fn sides(&mut self, other: bool) {
        (self.other, self.mirrored) = (other, other);
    }
    /// What of them others cannot walk through (0x8B700, 0x32C4A0): standing it is upright, whatever the pose is.
    fn body(&self, all: &[Fighter], size: f32) -> Vec<Shape> {
        let bones = self.bones(all);
        let upright = |k: usize, [low, high]: [f32; 2], r: f32| {
            let at = bones[k].1;
            (at.xz(), [at.y + low, at.y + high], r * size)
        };
        let round = |k: usize, up: f32, r: f32| {
            let at = bones[k].1 + bones[k].0 * (Vec3::Y * up);
            (at.xz(), [at.y; 2], r * size)
        };
        // (the hips' and the neck's)
        let (hips, neck) = (|r| upright(2, [-1.8, 0.85], r), |r| upright(1, [-1.4, 0.45], r));
        match self.doing {
            Free | Land | Win => vec![hips(0.2), neck(0.325)],
            Jump | JumpAttack => vec![hips(0.3)],
            Attack | Grab | Stomp => vec![hips(0.2)],
            Hit | Fall | Down | Rise => vec![round(2, -0.35, 0.25), round(0, -0.1, 0.3), round(1, 0.1, 0.2)],
            _ => vec![hips(0.2), neck(0.25)],
        }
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
        if let Some(g) = self.gaze {
            let (was, neck) = now[1];
            if g.on {
                now[1].0 = g.turn();
            }
            let head = now[1].0;
            for (k, [yaw, pitch]) in g.eyes.into_iter().enumerate() {
                let (turn, at) = &mut now[15 + k];
                *at = neck + head * (was.inverse() * (*at - neck));
                *turn = head * Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
            }
        }
        now
    }
    /// The eyes' next turns on the head: to `at` too, within what each can (0x8F5A0).
    fn eyes(&self, all: &[Fighter], at: Vec3) -> [[f32; 2]; 2] {
        let mut eyes = [[0.; 2]; 2];
        if self.hp == 0 || self.doing == Win {
            return eyes;
        }
        let bones = self.seen(all);
        let round = all[self.fighter].head.2.map(|p| p.map(|v| f32::from(v) * PI / 32768.));
        // (nothing is nearer than a metre)
        let way = at - bones[1].1;
        let at = bones[1].1 + way * (1. / way.length().max(0.01)).max(1.);
        for k in 0..2 {
            let way = bones[1].0.inverse() * (at - bones[15 + k].1);
            let (mut yaw, pitch) = (way.x.atan2(way.z), (-way.y).atan2(way.x.hypot(way.z)));
            // (the two do not look apart)
            if k == 1 && eyes[0][0] < f32::to_radians(-10.) && yaw > f32::to_radians(20.) {
                yaw = eyes[0][0];
            }
            // the other eye's are its mirror
            let side = if k == 0 { 1. } else { -1. };
            let part = round.windows(2).fold(1f32, |part, e| {
                let ([x, y], d) = (e[0], [e[0][0] - e[1][0], e[0][1] - e[1][1]]);
                let t = (d[0] * y * side - d[1] * side * x) / (d[0] * yaw - d[1] * side * pitch);
                if t > 0. && t < part { t } else { part }
            });
            eyes[k] = [yaw * part, pitch * part];
        }
        eyes
    }
    /// Between the eyes.
    fn sight(bones: &Bones) -> Vec3 {
        bones[15].1.midpoint(bones[16].1)
    }
    /// Whether they look at the other in what they do, and then whether the head goes with the chest (0x8E3C0). Here
    /// it is in every stance, not in some.
    fn looks(&self) -> Option<bool> {
        matches!(self.doing, Free | Step).then(|| (0x12..0x30).contains(&self.action) && self.action != 0x14)
    }
    /// The head's next tick: towards `at`, or as the motion has it (0x8EAE0).
    fn look(&mut self, all: &[Fighter], at: Vec3) {
        const UNIT: f32 = PI / 32768.;
        let looks = self.looks();
        if let Some(g) = &mut self.gaze {
            g.on = false;
        }
        let bones = self.seen(all);
        let (body, head) = (bones[0].0, bones[1].0);
        let (x, y, z) = (body * Vec3::X, body * Vec3::Y, body * Vec3::Z);
        let chest = [(-x.z).atan2(x.x), (-z.y).atan2(y.y)];
        let was = self.gaze.filter(|_| looks.is_some());
        let mut g = was.unwrap_or_else(|| Gaze::of(head, chest));
        if let Some(mut held) = looks {
            // (the disc also has everybody's chin down by up to 15 degrees: then nobody looks in the other's eyes)
            let [down, up, mut left, mut right, _, _, _, roll] = all[self.fighter].head.0.map(f32::from);
            if self.turned(all) {
                (left, right) = (-right, -left);
            }
            let way = at - Self::sight(&bones);
            // from the chest on; somebody behind them is looked at over the shoulder it went to first
            let mut to = wrap(way.x.atan2(way.z) - chest[0]);
            if to.abs() > PI * 5. / 6. {
                g.side = if g.side == 0. { -1. } else { g.side };
                to = g.side * PI * 5. / 6.;
            } else if to.abs() > PI / 3. {
                (g.side, to) = if g.side == -to.signum() { (0., 0.) } else { (to.signum(), to) };
            } else {
                g.side = 0.;
            }
            let goal = [to, wrap((-way.y).atan2(way.x.hypot(way.z)) - chest[1])];
            // (as far as the disc lets them, or a neck goes)
            let (side, nod) = (PI * 0.4, PI / 3.);
            let near = [
                goal[0].clamp((right * UNIT).min(-side), (left * UNIT).max(side)),
                goal[1].clamp((down * UNIT).min(-nod), (up * UNIT).max(nod)),
            ];
            held |= near != goal;
            // how far it is from the chest's way now
            let last = if held { g.chest } else { chest };
            let now = [wrap(g.yaw - last[0]), wrap(g.pitch - last[1])];
            let by = [0, 1].map(|k| wrap(near[k] - now[k]));
            let step = |by: f32, part: f32, most: f32| (by * part).clamp(-most.to_radians(), most.to_radians());
            // (back to the front it is faster)
            let turn = if (by[0] >= 0.) == (now[0] >= 0.) { step(by[0], 0.25, 8.) } else { step(by[0], 0.25, 12.) };
            g.yaw = wrap(chest[0] + now[0] + turn);
            g.pitch = wrap(chest[1] + now[1] + step(by[1], 0.25, 8.));
            g.roll += step(wrap(near[0] * roll / 256. - g.roll), 0.25, 4.);
            (g.chest, g.on) = (chest, true);
        }
        self.gaze = Some(g);
        g.eyes = self.eyes(all, at);
        self.gaze = Some(g);
    }
    fn play(&mut self, all: &[Fighter], doing: Doing, motion: u16) {
        self.was = Some(self.seen(all));
        // (how they show themselves has its own cameras)
        (self.other, self.mirrored) = if doing == Win { (false, false) } else { self.side(all, motion) };
        self.lent = None;
        self.left = NONE;
        self.slammed = false;
        (self.pace, self.part, self.still, self.heard) = (1., 0., 0, -1);
        self.fresh = 0;
        self.doing = doing;
        self.motion = motion;
        self.frame = all[self.fighter].begin(motion);
        self.struck = 0;
        self.owed.clear();
        self.against = None;
    }
    fn act(&mut self, all: &[Fighter], doing: Doing, action: u16) {
        self.play(all, doing, all[self.fighter].action(action).0);
        self.action = action;
    }
    /// Who has done nothing yet stands as they do: Jann Lee and Genra have a stance of their own.
    fn enter(&mut self, all: &[Fighter]) {
        if (self.doing, self.action, self.motion) == (Free, 0, 0) {
            self.motion = all[self.fighter].action(0).0;
        }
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
    /// The hit of their attack that is on now: its bit of `struck`, and the parts that hit.
    fn strikes(&self, f: &Fighter) -> Option<(u32, usize)> {
        let [start, active, ..] = f.frames(self.action);
        let list = f.script(self.motion).map(|s| s.0.as_slice()).unwrap_or_default();
        let whole = [[start + 1, start + active + 1, 1]];
        let list = if list.is_empty() { &whole } else { list };
        let on = |h: &&[u16; 3]| (h[0]..h[1].max(h[0] + 1)).contains(&self.frame);
        let (k, h) = list.iter().take(32).enumerate().find(|(_, h)| on(h))?;
        (self.struck >> k & 1 == 0).then_some((1 << k, h[2].into()))
    }
    /// The hands are out for a throw.
    fn reaches(&self, f: &Fighter) -> bool {
        let [start, active, ..] = f.frames(self.action);
        self.doing == Grab && self.struck == 0 && (start..=start + active).contains(&self.frame)
    }
    /// The throw this reach leads to with `b`, as they stand.
    fn catches(&self, f: &Fighter, b: &Player) -> Option<u16> {
        let behind = self.face.dot(b.face) > 0.3;
        let column = 4 * usize::from(b.crouching()) + 2 * usize::from(behind);
        let act = *f.grabs.get(usize::from(f.action(self.action).3))?.get(column)?;
        (act < 0xfff0 && f.action(act).2 == state::THROW).then_some(act)
    }
    /// In a hold, and it is the time to catch the attack of `a`, who is before them.
    fn holds(&self, all: &[Fighter], a: &Player) -> bool {
        self.doing == Hold
            && a.face.dot(self.face) <= 0.3
            && self.frame <= all[self.fighter].frames(self.action)[1]
            && all[a.fighter].script(a.motion).is_none_or(|s| {
                let [from, to] = op::CATCH.map(|o| s.of(o).next());
                from.is_none_or(|o| o.0 <= a.frame) && to.is_none_or(|o| a.frame <= o.0)
            })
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
        let of = |a: u16| {
            let motion = f.action(a).0;
            let (up, along) = look(&f.bones(&f.skeleton, motion, 0, Vec2::ZERO, 0., Vec2::Y));
            (up, if self.side(all, motion).1 { along * Vec2::new(-1., 1.) } else { along })
        };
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
    /// Their string can go on now.
    fn opens(&self, f: &Fighter) -> bool {
        let ways = f.script(self.motion).into_iter().flat_map(|s| &s.2);
        let mut ways = ways.filter(|o| op::OPEN.contains(&o[1]) || o[1] == op::SHUT);
        ways.clone().next().map_or(self.frame >= f.opens(self.action), |_| {
            ways.rfind(|o| o[0] <= self.frame).is_some_and(|o| o[1] != op::SHUT)
        })
    }
    /// A hit of their attack is on or still to come.
    fn swings(&self, all: &[Fighter]) -> bool {
        let f = self.from(all);
        let [start, active, ..] = f.frames(self.action);
        let end = f.script(self.motion).and_then(|s| s.0.last()).map_or(start + active, |h| h[1]);
        matches!(self.doing, Attack | JumpAttack) && self.frame <= end
    }
    /// Nothing stops a blow now: stunned, in the air, or done with an attack that is not over.
    fn bare(&self, all: &[Fighter]) -> bool {
        match self.doing {
            Hit => self.stun.is_some(),
            Fall | Land => true,
            Attack | JumpAttack => !self.swings(all),
            _ => false,
        }
    }
    fn choose(&self, f: &Fighter, now: &Now, opens: bool) -> Option<u16> {
        let look = |sets: &[usize], within: i16| {
            let (ago, buttons) = self.ring.press(within.min(self.since - 1))?;
            let sets = if sets.is_empty() {
                let n = commands::set(buttons);
                match self.doing {
                    Attack => vec![n + 7],
                    // (set 3 is for one whose back is turned, which nobody's is here)
                    _ if common::JUMP.contains(&now.action) => vec![7, n],
                    _ => vec![n],
                }
            } else {
                sets.to_vec()
            };
            let found = sets.iter().find_map(|&s| commands::find(f.sets.get(s)?, &self.ring, ago, now, |n| f.can(n)));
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
            Attack => self.opens(f).then(|| look(&[], self.frame as i16)).flatten(),
            Jump => {
                let k = common::JUMP.iter().position(|&a| a == self.action)?;
                look(&[[9, 8, 10][k]], 10)
            }
            // (the caller has looked whether one `wakes`)
            Hit => look(&[], 10).filter(hold),
            Throw if opens => look(&[5, 16], self.frame as i16),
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
        let at = at.max(self.frame);
        self.frame = at;
        self.heard = i32::from(at) - 1;
        self.since = 0;
        self.stun = None;
        self.strung = false;
    }

    /// One tick of the motion and of what follows it.
    fn advance(&mut self, all: &[Fighter], toward: Vec2, danger: bool, gap: f32) {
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
            let side = if self.turned(all) { a.x - b.x } else { b.x - a.x };
            self.pos += ground(self.face, side, b.z - a.z);
        }
        let (turns, to) = if self.looped() { f.again(self.motion) } else { (length, 0) };
        let over = if self.left == NONE {
            self.frame >= turns.min(length)
        } else {
            self.left = self.left.saturating_sub(1);
            self.left == 0
        };
        let posing = self.doing == Win && self.motion != f.action(common::STANCE).0;
        if self.looped() && over && !posing {
            if self.doing == Free && f.action(self.action).1 == common::SETTLES.0 {
                self.act(all, Free, common::SETTLES.1);
            } else {
                self.frame = turns.min(length) - 1;
                let was = self.seen(all);
                (self.frame, self.heard) = (to, i32::from(to) - 1);
                // (Brad Wong's and Leifang's stances do not end as they begin)
                if was.iter().zip(&self.bones(all)).any(|(a, b)| a.1.distance(b.1) > 0.15) {
                    (self.was, self.fresh) = (Some(was), 0);
                }
            }
        }
        if self.doing == Attack {
            let [start, .., home] = f.frames(self.action);
            if self.frame <= if home == 0 { start } else { home } {
                self.face = toward;
            }
        }
        match self.doing {
            Jump if self.frame < OFF && common::JUMP.contains(&self.action) => {}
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
                        let from = if self.action == common::LEAP { common::LEAPT } else { common::LAND };
                        // (the last one has no motion for it)
                        if f.can(from) { self.act(all, Land, from) } else { self.settle(all, toward) }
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
            Free => self.stand(all, toward, danger, gap),
            Step if self.action == common::DASH[0] && self.frame >= DASHED && self.ring.way().way == AHEAD => {
                self.act(all, Free, common::RUN);
            }
            Step if over => self.settle(all, toward),
            // (its end is a pose to stay in)
            Win => self.frame = self.frame.min(length - 1),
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
    fn stand(&mut self, all: &[Fighter], toward: Vec2, danger: bool, gap: f32) {
        self.face = toward;
        let held = self.ring.held();
        let Way { way, age, last, lasted, twice } = self.ring.way();
        let (ahead, back) = (way & AHEAD != 0, way & BACK != 0);
        if held & F != 0 || (back && danger && way & UP == 0) {
            self.go(all, Free, common::GUARD[usize::from(way & DOWN != 0)]);
        } else if way & UP != 0 && age > if way == UP { 5 } else { 3 } {
            // (a guard button that comes a little later makes it a high hold)
            let k = if ahead { 0 } else { 1 + usize::from(back) };
            // (the disc's motions of the other two are the stance: they never got their own)
            self.play(all, Jump, all[self.fighter].action(common::JUMP[1]).0);
            self.action = common::JUMP[k];
            self.rise = PLAIN[0] * AIR * 0.5 - 1e-4;
            (self.drift, self.pull) = (self.face * (AWAY[k] / AIR), PLAIN);
        } else if way & DOWN != 0 {
            self.go(all, Free, common::CROUCH[if ahead { 1 } else { 2 * usize::from(back) }]);
        } else if self.action == common::STOP && !back && self.frame + 1 < self.from(all).length(self.motion) {
        } else if self.action == common::RUN && !back {
            if !ahead || gap < CLOSE {
                // (the last one has no motion for it)
                let can = all[self.fighter].can(common::STOP);
                self.act(all, Free, if can { common::STOP } else { common::STANCE });
            }
        } else if twice && age < 3 && (way == AHEAD || way == BACK) {
            self.act(all, Step, common::DASH[usize::from(back)]);
        } else if ahead || back {
            self.go(all, Free, common::WALK[usize::from(back)]);
        } else if way == 0 && age == 1 && lasted < 7 && (last == UP || last == DOWN) {
            // (up is into the picture, whichever way they look)
            let left = ((last == DOWN) == self.right) != self.foot(all);
            self.act(all, Step, common::SIDE[usize::from(left)]);
        } else if (self.doing, self.action) != (Free, common::SETTLES.1) {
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
    /// Of a neon letter.
    Burst,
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
            Fx::Burst => 40,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// This player is introduced.
    Intro(usize, u16),
    Ready(u16),
    Play,
    /// This one goes over the edge.
    Drop(usize, u16),
    Result(u16),
    /// The last ticks are seen again, twice.
    Replay(u16),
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
impl Counter {
    fn any(self) -> bool {
        matches!(self, Self::High | Self::Plain)
    }
}
/// A sound to play now: of a player's voice (which player), what a player says, one of the common ones, or one of the
/// announcer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Voice(usize, u16),
    Speech(usize, u16),
    Common(u16),
    Line(u16),
    /// Of one of the arena's things as it is hit.
    Thing(usize),
}
/// Something breaks.
const CRASH: u16 = 0x11;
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

/// The partner in a throw of player `side`, whose place they take at its end.
#[derive(Clone)]
pub struct Help {
    pub player: Player,
    side: usize,
    /// The throw it is of the thrower's `Fighter::paired`.
    pair: usize,
    /// They run up to the throw of their own: how far a tick, and for how many yet.
    run: Option<(Vec2, u16)>,
}

/// A tick to be seen again.
struct Past {
    players: Vec<Player>,
    leaving: Option<(Player, u16)>,
    bench: [Vec<Waiting>; 2],
    help: Option<Help>,
    puffs: Vec<Puff>,
    cues: Vec<Cue>,
    broken: u64,
    blows: Vec<(usize, u32)>,
    shake: u8,
}

#[derive(Clone)]
pub struct Fight {
    pub mode: Mode,
    /// Two to four. The even ones are on the left.
    pub players: Vec<Player>,
    /// Who waits on each side, the next one first.
    pub bench: [Vec<Waiting>; 2],
    /// Who runs out after they changed places, and for how long yet.
    pub leaving: Option<(Player, u16)>,
    pub help: Option<Help>,
    /// Who of the players the computer plays. The others get the pads in their order.
    pub com: [bool; 4],
    /// From the left of the picture to the right; it turns as the players go round each other.
    pub line: Vec2,
    /// Of the teams.
    pub wins: [u8; 4],
    pub phase: Phase,
    pub time: u16,
    pub rules: Rules,
    pub paused: bool,
    /// Where the pause's menu is, and whether it shows the commands.
    pub cursor: usize,
    pub list: bool,
    pub puffs: Vec<Puff>,
    pub camera: Camera,
    /// Whose direction was held when left and right changed places: it means the same until it is let go.
    turned: [bool; 4],
    pub round: u16,
    pub ticks: u32,
    pub cues: Vec<Cue>,
    /// The arena's; without one the floor is flat.
    pub ground: Option<Arc<Ground>>,
    /// What to say of the last hit, for how long yet, and whose it is.
    pub word: Option<(&'static str, u8, usize)>,
    /// Which of the arena's things are no more, a bit for each; those that were hit, and how many ticks ago.
    pub broken: u64,
    pub blows: Vec<(usize, u32)>,
    /// The ticks somebody has been falling down the tower.
    sunk: Option<u16>,
    /// Who fell, until the others are down there too.
    fell: Option<usize>,
    /// How long the camera shakes yet.
    pub shake: u8,
    /// Where the one who falls went over, and the way back from there.
    edge: (Vec2, Vec2),
    quiet: u16,
    /// Of the computer's chances.
    pub seed: u32,
    cpu: [u16; 4],
    think: [u8; 4],
    /// It saw an attack or a chance a tick ago.
    saw: [bool; 4],
    /// Ticks until a side can change places again, and its buttons of the last tick.
    wait: [u16; 2],
    pressed: [u16; 2],
    /// What somebody says who is shown alone.
    pub words: Option<String>,
    /// The last ticks, and what is to go on after they are seen again.
    past: VecDeque<Arc<Past>>,
    /// Who won what it shows.
    won: Option<usize>,
    now: Option<Arc<Past>>,
    /// The buttons of the last tick, to see new ones.
    held: u16,
    /// Who is shown, and which of their intros or poses; they have been introduced.
    shown: Option<(usize, usize)>,
    met: bool,
    /// Where the camera looked last at an intro.
    from: (Vec3, Vec3),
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

/// How steps and bodies sound on the floor and in water, by their ops' numbers from 1 on (0x32DFBC, 0x32DEDC).
const FLOORS: [[[u16; 5]; 2]; 2] =
    [[[0x34, 0x22, 0x12, 0xf, NONE], [0x40, 0x41, 0x12, 0xf, NONE]], [[18, 15, 16, 17, 19], [67, 67, 70, 70, 70]]];
/// How long the last blow is slow.
const SLOW: u16 = 30;
/// When the last seconds are seen again, and when the winner poses; how many ticks are kept to be seen.
pub const REPLAY: u16 = 90;
pub const POSE: u16 = REPLAY + 2;
const KEPT: usize = 268;
/// It stays at its last picture so long.
const HELD: usize = 38;
/// The replay's second camera; the third is there for the last blow.
const SECOND: usize = 75;
/// How long an intro is, and the camera's way for who stands on the right and on the left: the disc has none.
const INTRO: u16 = 115;
/// What it looks at, over the floor.
const CHEST: f32 = 1.4;
/// And how long it flies from the last one to the fight.
const SWING: u16 = 42;
const INTROS: [(Look, Look, u32); 2] = [
    ([0., 15500., 35.5, 3., 0., -0.35, 0.], [0., 4900., 35.5, 3., 0., -0.35, 0.], INTRO as u32),
    ([-900., -3600., 35.5, 1.9, 0., -0.1, 0.], [-900., -1500., 35.5, 1.9, 0., -0.1, 0.], INTRO as u32),
];
/// So many puffs at once.
pub const PUFFS: usize = 48;

impl Fight {
    pub fn new(mode: Mode, ids: &[usize], rules: Rules) -> Self {
        let team = |i: usize| if mode == Mode::Teams { i % 2 } else { i };
        // (the sides choose in turn)
        let bench = |side: usize| {
            let all = ids.iter().enumerate().skip(2).filter(|w| mode.bench() && w.0 % 2 == side);
            all.map(|(pick, &fighter)| Waiting { pick, fighter, hp: rules.life, rest: rules.life }).collect()
        };
        let count = if mode.bench() { 2 } else { ids.len() };
        let player = |(i, &id)| Player {
            hp: rules.life,
            rest: rules.life,
            ..Player::new(i, team(i), id, mode.place(i, count, Vec2::X))
        };
        Self {
            mode,
            players: ids.iter().enumerate().take(count).map(player).collect(),
            bench: [0, 1].map(bench),
            leaving: None,
            help: None,
            com: match mode {
                Mode::Demo | Mode::Watch => [true; 4],
                Mode::Versus | Mode::Practice => [false; 4],
                _ => [false, true, true, true],
            },
            rules,
            line: Vec2::X,
            phase: if mode == Mode::Practice { Phase::Play } else { Phase::Ready(READY) },
            wins: [0; 4],
            time: rules.time,
            paused: false,
            cursor: 0,
            list: false,
            puffs: vec![],
            camera: Camera::default(),
            turned: [false; 4],
            round: 1,
            ticks: 0,
            cues: vec![],
            ground: None,
            word: None,
            broken: 0,
            blows: vec![],
            sunk: None,
            fell: None,
            shake: 0,
            edge: (Vec2::ZERO, Vec2::X),
            quiet: 0,
            seed: 9029,
            cpu: [0; 4],
            think: [0; 4],
            saw: [false; 4],
            wait: [0; 2],
            pressed: [0; 2],
            words: None,
            past: VecDeque::new(),
            won: None,
            now: None,
            held: 0,
            shown: None,
            met: false,
            from: (Vec3::ZERO, Vec3::ZERO),
        }
    }
    /// The life of a side: of who fights, and in a tag battle of the partner too.
    fn lives(&self) -> [u16; 4] {
        let mut life = [0; 4];
        self.players.iter().for_each(|p| life[p.team] += p.hp);
        if self.mode == Mode::Tag {
            for (l, b) in life.iter_mut().zip(&self.bench) {
                *l += b.iter().map(|w| w.hp).sum::<u16>();
            }
        }
        life
    }
    /// The team that has the most life left.
    pub fn winner(&self) -> Option<usize> {
        let life = self.lives();
        let most = life.into_iter().max()?;
        life.iter().position(|&l| l == most).filter(|_| life.iter().filter(|&&l| l == most).count() == 1)
    }
    /// Who won the match, once it is over: the most rounds. None: a drawn match.
    pub fn champion(&self) -> Option<usize> {
        let most = self.wins.into_iter().max()?;
        let mut best = (0..4).filter(|&t| self.wins[t] == most);
        best.next().filter(|_| best.next().is_none())
    }
    /// Who the last words are about: of the round, or of the match.
    pub fn best(&self) -> Option<usize> {
        if self.finished() { self.champion() } else { self.winner() }
    }
    /// The round counts for whoever has the most life left; a drawn one for each of them, or it could go on for ever.
    pub(crate) fn score(&mut self) {
        let life = self.lives();
        let most = life.into_iter().max().unwrap_or(0);
        for t in 0..4 {
            if life[t] == most && self.players.iter().any(|p| p.team == t) {
                self.wins[t] += 1;
            }
        }
    }
    /// How many teams still stand.
    pub fn left(&self) -> usize {
        let life = self.lives();
        life.into_iter().filter(|&l| l > 0).count()
    }
    /// Who are not on i's side, the one they face first.
    fn enemies(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let foe = self.players[i].foe;
        let teams: Vec<_> = self.players.iter().map(|p| p.team).collect();
        let rest = (0..teams.len()).filter(move |&j| j != foe && teams[j] != teams[i]);
        std::iter::once(foe).chain(rest)
    }
    /// Among more than two each faces the nearest who still stands, and changes only for a much nearer one.
    fn aim(&mut self) {
        for i in 0..if self.players.len() > 2 { self.players.len() } else { 0 } {
            let p = &self.players[i];
            let far = |j: usize| {
                let q = &self.players[j];
                let kept = if j == p.foe { 0.7 } else { 0. };
                p.pos.distance(q.pos) - kept + if q.hp == 0 { 1000. } else { 0. }
            };
            if matches!(p.doing, Free | Down | Rise)
                && let Some(j) = self.enemies(i).min_by(|&a, &b| far(a).total_cmp(&far(b)))
            {
                self.players[i].foe = j;
            }
        }
    }
    /// All of it in one number: two computers that play the same match have the same.
    pub fn hash(&self) -> u32 {
        let mut h = self.ticks ^ self.seed;
        let mut add = |n: u32| h = (h ^ n).wrapping_mul(0x0100_0193).rotate_left(5);
        for p in &self.players {
            let place = [p.pos.x, p.pos.y, p.height, p.face.x, p.face.y].map(f32::to_bits);
            place.into_iter().for_each(&mut add);
            [p.hp, p.action, p.motion, p.frame, p.foe as u16, p.mirrored.into()]
                .into_iter()
                .for_each(|n| add(n.into()));
        }
        [self.line.x, self.line.y].into_iter().for_each(|n| add(n.to_bits()));
        [self.broken as u32, (self.broken >> 32) as u32].into_iter().for_each(&mut add);
        self.bench.iter().flatten().for_each(|w| add(u32::from(w.hp) << 8 | w.pick as u32));
        h
    }
    /// One person against the computer.
    pub fn alone(&self) -> bool {
        let bench = self.mode.bench() && !self.com[0] && self.com[1];
        bench || self.mode == Mode::Solo || self.mode.ladder()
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
        let skill = usize::from(self.rules.skill.min(2));
        let (a, b) = (&self.players[i], &self.players[self.players[i].foe]);
        let f = &all[a.fighter];
        // a string goes on, or not
        if a.doing == Attack {
            if a.struck != 0 && !a.strung && a.opens(f) {
                let (next, often) = (f.strings(a.action), STRINGS[skill] / if b.doing == Blocked { 2 } else { 1 });
                self.players[i].strung = true;
                if self.random(100) < often
                    && let Some(n) = self.pick(&next, |n| f.depth(n, 4))
                {
                    self.players[i].start(all, n);
                    self.ready(i);
                }
            }
            return 0;
        }
        let gap = a.pos.distance(b.pos);
        let stunned = a.wakes(all);
        let free = a.doing == Free || stunned;
        // (nobody sees an attack before its first ticks are over)
        let attacked = gap < 2.2 && b.frame > 8 && b.swings(all);
        let bare = b.hp > 0 && b.bare(all);
        let sees = free && (attacked || bare);
        if sees && !self.saw[i] {
            self.think[i] = self.think[i].min(SEES[skill]);
        }
        self.saw[i] = sees;
        if self.think[i] > 0 {
            self.think[i] -= 1;
            return self.cpu[i];
        }
        let r = self.random(100);
        self.think[i] = [22, 8, 2][skill] + (r % 13) as u8;
        let (a, b) = (&self.players[i], &self.players[self.players[i].foe]);
        let right = ((b.pos - a.pos).dot(self.line) > 0.) != self.turned[i];
        let (toward, away) = if right { (button::RIGHT, button::LEFT) } else { (button::LEFT, button::RIGHT) };
        let coming = all[b.fighter].attack(b.action);
        let holds = attacked && r < HOLDS[skill];
        // (now and then they take a low one for a high one, or the other way round)
        let low = coming.is_some_and(|t| t.level == 3) != r.is_multiple_of(5);
        self.cpu[i] = match r {
            _ if holds => 0,
            _ if attacked && r < HOLDS[skill] + 45 => 4 | if low { button::DOWN } else { 0 },
            _ if bare && gap > 1.5 => toward,
            0..=54 if gap > 1.5 => toward,
            55..=58 if gap > 1.5 => toward | button::UP,
            59..=62 => away,
            63..=65 => button::DOWN,
            _ => 0,
        };
        if !free || b.doing == Win || b.hp == 0 {
            return self.cpu[i];
        }
        let of = |sets: std::ops::Range<usize>, s: u8| -> Vec<u16> {
            let all = sets.filter_map(|s| f.sets.get(s)).flatten().filter_map(|c| commands::action(c));
            all.filter(|&n| f.action(n).2 == s && f.can(n)).collect()
        };
        let strikes = || -> Vec<u16> {
            let own = [20, 21, 23, 24].into_iter().filter_map(|s| f.sets.get(s)).flatten();
            let own = own.filter(|c| commands::plain(c, NONE)).filter_map(|c| commands::action(c));
            let own = own.filter(|&n| f.can(n) && state::strikes(f.action(n).2));
            own.chain(common::PUNCH..common::PUNCH + 3).chain(common::KICK..common::KICK + 3).collect()
        };
        let n = if holds {
            // a hold, for the attack that comes
            let kind = coming.map_or(-1, |t| t.hold);
            let mut list = of(19..20, state::HOLD);
            list.retain(|&n| caught(f, n, kind).is_some());
            self.pick(&list, |_| 0)
        } else if stunned || attacked {
            None
        } else if b.doing == Down {
            // the attacks on one who lies, before they are up
            let often = b.lie < 40 && gap < STAMP && r >= 100 - [10, 25, 45][skill];
            if often { self.pick(&of(20..27, state::STOMP), |_| 0) } else { None }
        } else if bare {
            // on one in a stun what throws off the feet, on one in the air a string, else what is fast
            let (stun, air) = (b.doing == Hit, b.doing == Fall);
            let key = |n: u16| {
                let a = f.attack(n).filter(|_| stun);
                let up = a.and_then(|a| f.reaction(*a.reactions.first()?)).is_some_and(|r| r.3 != 255);
                let more = if air { f.depth(n, 2) } else { 0 };
                (up, a.map_or(0, |a| a.damage), more, u16::MAX - f.frames(n)[0])
            };
            if gap < 2. && r < TAKES[skill] { self.pick(&strikes(), key) } else { None }
        } else if gap < REACH && r >= if b.guarding() || b.doing == Hold { 100 - TAKES[skill] / 2 } else { 91 } {
            let mut list = of(22..23, state::GRAB);
            list.extend(f.grab());
            self.pick(&list, |_| 0)
        } else if (gap < 1.6 || (gap < 2.4 && r > 80)) && r >= [45, 30, 15][skill] {
            self.pick(&strikes(), |n| f.depth(n, 4))
        } else {
            None
        };
        if let Some(n) = n {
            self.players[i].start(all, n);
            self.ready(i);
        }
        self.cpu[i]
    }
    /// The best of three of the list: the computer neither does always the same nor just anything.
    fn pick<K: Ord>(&mut self, list: &[u16], key: impl Fn(u16) -> K) -> Option<u16> {
        let some = [(); 3].map(|()| self.random(list.len()));
        some.into_iter().filter_map(|k| list.get(k).copied()).max_by_key(|&n| key(n))
    }

    /// What a new action needs of the two: attacks go towards the other.
    fn ready(&mut self, i: usize) {
        let toward = (self.players[self.players[i].foe].pos - self.players[i].pos).normalize_or(self.line);
        let p = &mut self.players[i];
        p.face = toward;
    }

    /// What the scripts have for this tick: sounds, a throw's damages, and more.
    fn script(&mut self, all: &[Fighter], i: usize) {
        let p = &self.players[i];
        if let Some(script) = p.from(all).script(p.motion) {
            for &[_, id] in script.1.iter().filter(|s| p.passes(s[0])) {
                match id {
                    0..0x100 => self.cues.push(Cue::Common(id)),
                    0x8000.. => self.cues.push(Cue::Speech(i, id & 0x7fff)),
                    // (the high byte: whose voice. Moves name those of others too, who are heard if they are here)
                    0x1000..0x2500 => {
                        let theirs = |k: &usize| all[self.players[*k].fighter].voice_slot() == Some(id >> 8);
                        let whose = Some(i).filter(theirs).or_else(|| (0..self.players.len()).find(theirs));
                        self.cues.extend(whose.map(|k| Cue::Voice(k, id & 0xff)));
                    }
                    _ => {}
                }
            }
            let now = |op: u16| script.of(op).filter(|o| p.passes(o.0)).map(|o| o.1).last();
            if now(op::STRUCK).is_some() {
                self.cues.push(Cue::Common(self.players[p.by].blow[usize::from(p.countered)]));
            }
            for (k, op) in op::CRY.into_iter().enumerate() {
                if let Some(id) = now(op).and_then(|n| all[p.fighter].cries.get(3 * k + usize::from(n))) {
                    self.cues.push(Cue::Voice(i, id & 0xff));
                }
            }
            let floor = op::FLOOR.map(now);
            let blow = op::SOUND.map(now);
            if script.of(op::SHAKE).any(|o| p.passes(o.0)) {
                self.shake = SHAKE;
            }
            let mood = now(op::FACE);
            let still = script.of(op::STILL).filter(|o| p.passes(o.0)).map(|o| o.1).max();
            let p = &mut self.players[i];
            if let Some(n) = mood {
                p.mood.start(p.lent.unwrap_or(p.fighter), n.into());
            }
            p.still = still.unwrap_or(p.still);
            p.blow = [0, 1].map(|k| blow[k].unwrap_or(p.blow[k]));
            for (kind, n) in floor.into_iter().enumerate() {
                if let Some(n) = n {
                    self.tread(i, kind, n);
                }
            }
        }
        let p = &mut self.players[i];
        let due: u16 = p.owed.iter().filter(|o| p.passes(o.1)).map(|o| o.0).sum();
        p.heard = p.frame.into();
        if due > 0 {
            if let Some(k) = p.against.take() {
                self.smash(k);
            }
            self.hurt(i, due);
            self.puff(hit(due), self.players[i].bones(all)[0].1);
        }
    }

    /// Player i steps on the floor (0) or falls on it (1), sound n.
    fn tread(&mut self, i: usize, kind: usize, n: u16) {
        let wet = self.ground.as_ref().is_some_and(|g| g.water(self.players[i].pos));
        let list = FLOORS[kind][usize::from(wet)];
        self.cues.push(Cue::Common(list[usize::from(n.clamp(1, 5)) - 1]));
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
        // (who rolls on the floor only stops there)
        let root = |k| p.from(all).root(p.motion, k).y;
        let rolls = p.doing == Hit && (0..=p.frame.min(p.from(all).length(p.motion) - 1)).any(|k| root(k) < LOW);
        if !flies || rolls || p.slammed || hard < 0.012 || self.phase != Phase::Play {
            return;
        }
        let behind = usize::from(p.face.dot(stop.out) < 0.);
        let over = p.hp > 0 && stop.edge() && self.ground.as_ref().is_some_and(|g| g.falls.is_some());
        if !over && !stop.hard() {
            return;
        }
        // (0xA4840: within 30 degrees of straight at it, or 60; one only slides along it otherwise)
        let straight = hard / way.length();
        let slant = !over && stop.thing.is_none() && straight < 0.866;
        if slant && straight < 0.5 {
            return;
        }
        let lists = match stop.thing {
            _ if slant => [common::SLANT, common::SLANT_AIR],
            Some(_) => [common::THING, common::THING_AIR],
            None if stop.stone => [common::WALL, common::WALL_AIR],
            None => [common::SOFT, common::SOFT_AIR],
        };
        // (0xA5650: once until they are free again, not after a throw, and only from less than 2.5 m away)
        let high = p.height > 0.3;
        let leans = !p.leaned && !slant && !high && stop.thing.is_none() && p.pos.distance(p.met) < 2.5;
        let list = if over {
            common::EDGE
        } else if leans {
            common::LEAN
        } else {
            lists[usize::from(high)]
        };
        if over {
            self.edge = (p.pos, stop.out);
        }
        // (the tower's window does not stop them: they go through it as they fly)
        if over && self.window() {
            let p = &mut self.players[i];
            (p.rise, p.drift) = (p.rise.clamp(-0.02, 0.03), stop.out * -p.drift.length().clamp(0.09, 0.16));
            return self.drops(i, stop);
        }
        let p = &self.players[i];
        let Some(r) = g.reaction(list[behind]).filter(|r| g.has(r.0)) else { return };
        let at = p.bones(all)[1].1;
        let hips = p.from(all).root(p.motion, p.frame).y + p.height;
        let p = &mut self.players[i];
        p.react(all, Fall, r, None);
        (p.slammed, p.leaned) = (true, true);
        p.face = if behind == 1 { -stop.out } else { stop.out };
        p.height = (hips - g.root(r.0, 0).y).max(0.);
        (p.rise, p.drift, p.pull) = (0., Vec2::ZERO, PLAIN);
        // (it goes on to the side one came from)
        let on = g.root(r.0, g.length(r.0) / 2).x - g.root(r.0, 0).x;
        p.sides(slant && ground(p.face, on, 0.).dot(way) < 0.);
        self.shake = SHAKE;
        if over {
            (p.rise, p.drift) = (0.06, stop.out * -0.055);
            self.drops(i, stop);
        } else {
            // (a glancing one hurts less)
            self.hurt(i, if slant { 5 } else { 10 });
            self.puff(Fx::Land, at);
            if let Some(k) = stop.thing {
                self.smash(k);
            }
        }
    }
    /// Player i goes over the edge.
    fn drops(&mut self, i: usize, stop: Stop) {
        let p = &mut self.players[i];
        // (through the panel, not the pillar next to it: the picture cuts now anyhow)
        if let Some(g) = &self.ground
            && let Some(k) = g.panel(p.pos)
        {
            let along = stop.out.perp();
            let off = (p.pos - g.things[k].at).dot(along);
            let wide = g.things[k].radius;
            p.pos -= along * (off - off.clamp(-wide, wide));
        }
        self.edge = (p.pos, stop.out);
        self.phase = Phase::Drop(i, 0);
        self.camera.cut();
    }
    /// Player 0 flies at the first plain wall in one of 32 directions from the start, `turn` off the way straight at it.
    #[cfg(test)]
    pub fn throw_along(&mut self, all: &[Fighter], n: usize, turn: f32, high: f32, back: bool) -> Option<Vec2> {
        let g = self.ground.clone()?;
        let way = Vec2::from_angle(n as f32 * 0.196);
        let (far, stop) = g.ahead(g.start, way, 40., 0).filter(|s| s.1.hard() && !s.1.edge() && s.1.thing.is_none())?;
        let at = g.start + way * far;
        let way = Vec2::from_angle(turn).rotate(-stop.out);
        self.players[1].pos = g.keep(at, at + stop.out * 6., u64::MAX).0;
        self.players[1].stood = self.players[1].pos;
        let p = &mut self.players[0];
        p.pos = at - way * 0.9;
        if g.keep(p.pos, p.pos - way * 0.1, 0).1.is_some() || g.free(p.pos, g.start) < 1. {
            return None;
        }
        (p.stood, p.face) = (p.pos, if back { -way } else { way });
        let r = all[p.fighter].reaction(common::FALLS[1])?;
        p.react(all, Fall, r, None);
        (p.height, p.rise, p.drift) = (high, 0.05, way * 0.08);
        Some(stop.out)
    }
    /// Player 0 does `action` from the stance: how far a hand or foot is moved as they stand again; none: they do not.
    #[cfg(test)]
    pub fn ends(&mut self, all: &[Fighter], action: u16) -> Option<(f32, bool)> {
        let p = &mut self.players[0];
        p.settle(all, p.face);
        p.start(all, action);
        for _ in 0..400 {
            let was = p.bones(all);
            p.advance(all, p.face, false, 2.);
            if p.doing == Free {
                let far = p.bones(all).iter().zip(&was).skip(3).map(|(a, b)| a.1.distance(b.1)).fold(0., f32::max);
                return Some((far, p.mirrored));
            }
        }
        None
    }
    /// The motion player i is in, and whether it is mirrored.
    #[cfg(test)]
    pub fn shows(&self, i: usize) -> (u16, bool) {
        (self.players[i].motion, self.players[i].mirrored)
    }
    /// Player i flies at thing k, from where there is room; whether it was hit.
    #[cfg(test)]
    pub fn throw_at(&mut self, all: &[Fighter], i: usize, k: usize) -> bool {
        let Some(g) = self.ground.clone() else { return false };
        let at = g.things[k].at;
        let ways = (0..16).map(|n| Vec2::from_angle(n as f32 * 0.393));
        let Some(way) = ways.into_iter().find(|w| {
            let from = at - *w * 5.;
            let room = from.distance(at) - g.things[k].radius > 1.;
            room && g.free(from, at) == 1. && g.keep(from, from + *w * 0.1, 0).1.is_none()
        }) else {
            return false;
        };
        let away = at + way.perp() * 6.;
        self.players[1 - i].pos = g.keep(at, away, u64::MAX).0;
        self.players[1 - i].stood = self.players[1 - i].pos;
        let p = &mut self.players[i];
        p.pos = at - way * (g.things[k].radius + 0.6);
        (p.stood, p.face) = (p.pos, way);
        let Some(r) = all[p.fighter].reaction(common::FALLS[1]) else { return false };
        p.react(all, Fall, r, None);
        (p.height, p.rise, p.drift) = (1., 0.05, way * 0.08);
        for _ in 0..40 {
            self.tick(all, &Input::default());
            if !self.blows.is_empty() {
                return true;
            }
        }
        false
    }
    /// Player 0 flies (or `rolls` on the floor) at an edge, where there is room: whether they go over it.
    #[cfg(test)]
    pub fn throw_over(&mut self, all: &[Fighter], (at, out): (Vec2, Vec2), rolls: bool) -> bool {
        let Some(g) = self.ground.clone() else { return false };
        if g.free(at + out * 0.01, at + out * 3.) < 1. {
            return false;
        }
        let from = [at + out * 0.8, at + out * 2.8];
        for (p, from) in self.players.iter_mut().zip(from) {
            (p.pos, p.stood, p.face) = (from, from, out);
        }
        let p = &mut self.players[0];
        let Some(r) = all[p.fighter].reaction(common::FALLS[1]) else { return false };
        p.react(all, if rolls { Hit } else { Fall }, r, None);
        (p.height, p.rise, p.drift) = (1., 0.05, out * -0.08);
        (0..40).any(|_| {
            if rolls {
                self.players[0].pos -= out * 0.08;
                self.players[0].height = 0.;
            }
            self.tick(all, &Input::default());
            matches!(self.phase, Phase::Drop(..))
        })
    }
    /// Player 0 does throw `n` with a wall where it needs one: which throw comes of it.
    #[cfg(test)]
    pub fn throw_at_wall(&mut self, all: &[Fighter], n: usize) -> Option<(u16, u16)> {
        let g = self.ground.clone()?;
        let f = &all[self.players[0].fighter];
        let (action, becomes) = (f.walled[n].0, f.walled[n].1);
        let what = f.action(action);
        let (reach, turn) = if what.2 == state::HELD { &f.holds } else { &f.throws }[usize::from(what.3)].wall?;
        // (straight at the nearest wall of stone)
        let (at, stop) = (0..64).find_map(|k| {
            let way = Vec2::from_angle(k as f32 * PI / 32.);
            let (far, stop) = g.ahead(g.start, way, 40., 0).filter(|s| s.1.stone && !s.1.edge())?;
            (way.dot(-stop.out) > 0.95).then_some((g.start + way * far, stop))
        })?;
        let turn = -(turn as f32) / 32768. * PI;
        let face = ground(-stop.out, turn.sin(), turn.cos());
        let near = f.walled[n].2.max(0.) * 0.8;
        let pos = at + stop.out * if near > 0. { near } else { (reach * 0.8).min(1.5) };
        (self.players[1].pos, self.players[1].stood) = (pos, pos);
        let own = g.keep(pos, pos - face * 0.9, 0).0;
        (self.players[0].pos, self.players[0].stood, self.players[0].face) = (own, own, face);
        self.throw(all, 0, 1, action).then_some(())?;
        Some((self.players[0].action, becomes))
    }
    /// Thing k of the arena is hit: it breaks, or sheds what it bears.
    fn smash(&mut self, k: usize) {
        let Some(t) = self.ground.as_ref().and_then(|g| g.things.get(k)) else { return };
        self.broken |= u64::from(t.breaks) << k;
        self.blows.retain(|b| b.0 != k);
        self.blows.push((k, 0));
        // (the windows have a sound of their own)
        if t.kind == 0 || t.kind == PANEL && t.sounds.is_empty() {
            self.cues.push(Cue::Common(CRASH));
        }
        self.cues.push(Cue::Thing(k));
    }

    /// Whether somebody still falls past the arena's sign: then its letters burst one by one.
    fn sinks(&mut self, all: &[Fighter]) -> bool {
        let (Some(t), Some(g)) = (self.sunk, self.ground.clone()) else { return false };
        self.sunk = (t < SEEN).then_some(t + 1);
        if t >= LAST {
            return false;
        }
        let at = sunk(t);
        for p in &mut self.players {
            let falls = p.sinks();
            if falls {
                (p.pos, p.height) = (Vec2::new(at.x, at.z), at.y - p.floor);
                p.stood = p.pos;
            }
            if falls
                && t == TUMBLES
                && let Some(r) = all[p.fighter].reaction(common::FELL).filter(|r| all[p.fighter].has(r.0))
            {
                p.react(all, Fall, r, None);
            }
            if falls && t + 1 == LAST {
                p.height = LOW_AIR;
                (p.rise, p.pull) = (-0.3, PLAIN);
            }
        }
        for (k, t) in g.things.iter().enumerate() {
            let now = match t.kind {
                LETTER => at.y < t.high - 1.5,
                // (it comes down with them)
                DEBRIS => at.y - g.height(g.start) < 13. && self.blows.iter().all(|b| b.0 != k),
                _ => false,
            };
            if now && self.broken >> k & 1 == 0 {
                self.smash(k);
            }
            // (one blast after the other, all over it)
            let age = self.blows.iter().find(|b| b.0 == k && t.kind == LETTER).map_or(99, |b| b.1);
            if age < 24 && age % 2 == 0 {
                let any = |i: u32| ((age * 5 + i + k as u32 * 7) as f32 * 1.7).sin() * 0.5;
                let at = Vec3::new(t.at.x + 0.6 + any(0), t.high + 3. * any(1), t.at.y + 2.6 * any(2));
                self.puff(Fx::Burst, at);
            }
        }
        true
    }

    /// Who fell lies there until the others have come down too: those leap as they hit the floor.
    fn lies(&mut self, all: &[Fighter]) {
        let Some(i) = self.fell else { return };
        let down = self.players[i].doing == Down;
        let mut waits = !down;
        for (k, p) in self.players.iter_mut().enumerate().filter(|p| p.0 != i && p.1.hp > 0 && !p.1.gone) {
            if p.height > AWAIT / 2. && down {
                Self::comes(all, p);
            }
            waits |= k != i && (p.airborne() || p.doing == Land);
        }
        if waits { self.players[i].lie = 0 } else { self.fell = None }
    }
    /// They leap down, in the air already and their cry done.
    fn comes(all: &[Fighter], p: &mut Player) {
        p.act(all, Jump, common::LEAP);
        (p.frame, p.heard, p.was) = (63, 63, None);
        (p.height, p.rise, p.drift, p.pull) = (NEXT, -0.15, Vec2::ZERO, PLAIN);
    }

    /// Player j goes after the one who fell: ends what they do, runs to the edge and leaps.
    fn leap(&mut self, all: &[Fighter], j: usize) {
        let (edge, out) = self.edge;
        let p = &mut self.players[j];
        if p.action == common::LEAP && p.doing == Jump {
            return p.fly(all, PLAIN[0]);
        }
        // (a point outside: who stands at the edge still knows the way)
        let way = (edge - out - p.pos).normalize_or(-out);
        let from = p.pos;
        p.read(0, true);
        p.advance(all, way, false, f32::MAX);
        let mut near = (p.pos - edge).dot(out) < 1.;
        if let Some(g) = &self.ground {
            let (at, stop) = g.keep(from, p.pos, self.broken);
            (p.pos, p.floor) = (at, g.height(at));
            near |= stop.is_some();
        }
        p.stood = p.pos;
        let runs = p.doing == Step && p.action == common::RUN;
        if p.doing == Free || (runs && near) {
            p.act(all, Step, if near { common::LEAP } else { common::RUN });
        }
        if p.action == common::LEAP && p.frame >= LEAPS {
            (p.doing, p.rise, p.drift) = (Jump, LEAP[0], way * LEAP[1]);
        }
        if matches!(p.action, common::RUN | common::LEAP) {
            p.face = p.face.lerp(way, 0.25).normalize_or(way);
        }
    }

    fn space(&mut self, all: &[Fighter]) {
        let n = self.players.len();
        let tied = |p: &Player| matches!(p.doing, Throw | Thrown);
        let mut touching: Vec<(usize, usize, Vec2)> = vec![];
        let own: Vec<_> = self.players.iter().map(|p| p.pos).collect();
        for (i, j) in (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))) {
            let (a, b) = (&self.players[i], &self.players[j]);
            let free = !tied(a) && !tied(b) && !(a.gone || b.gone);
            let stamps = (a.doing == Stomp && b.doing == Down) || (b.doing == Stomp && a.doing == Down);
            if free && !stamps && own[i].distance(own[j]) < TOUCH && {
                // (who touches already is driven out farther than where it began)
                let size = if a.out > 0. && b.out > 0. { 1. } else { 0.8 };
                meet(&a.body(all, size), &b.body(all, size))
            } {
                touching.push((i, j, (b.stood - a.stood).normalize_or(self.line)));
            }
        }
        for (i, p) in self.players.iter_mut().enumerate() {
            if !touching.iter().any(|t| t.0 == i || t.1 == i) {
                p.out = 0.;
            }
        }
        for &(i, j, to) in &touching {
            let (a, b) = (&self.players[i], &self.players[j]);
            let more = APART[0] / own[i].distance(own[j]).max(0.01);
            let (by, out) = shoved([a, b], [own[i], own[j]], to, more.min(APART[1]));
            for (k, i) in [i, j].into_iter().enumerate() {
                (self.players[i].pos, self.players[i].out) = (self.players[i].pos + by[k], out[k]);
            }
        }
        for (i, j) in (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))) {
            let (a, b) = (&self.players[i], &self.players[j]);
            let lie = [a, b].map(|p| p.doing == Down);
            let (off, on) =
                (|p: &Player| tied(p) || p.gone || p.doing == Grab, |p: &Player| matches!(p.doing, Attack | Stomp));
            // (who strikes one on the floor is to reach them)
            if off(a) || off(b) || own[i].distance(own[j]) > TOUCH || (on(a) && lie[1]) || (on(b) && lie[0]) {
                continue;
            }
            let (deep, way) = inside(&a.bones(all), &b.bones(all), lie[0] || lie[1]);
            let by = way.normalize_or((own[j] - own[i]).normalize_or(self.line)) * (deep - 0.02).clamp(0., 0.06) * 0.5;
            self.players[i].pos -= by;
            self.players[j].pos += by;
        }
        for (i, j) in (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))) {
            let (a, b) = (&self.players[i], &self.players[j]);
            let (mut p, mut q) = (a.pos, b.pos);
            // nobody leaves the picture or the ring; one held by another is moved with them
            if n == 2 || (a.hp > 0 && b.hp > 0) {
                let far = FAR[usize::from(n > 2)];
                // (what brings one far off at once, a partner's throw, is made up for little by little)
                let axis = (q - p).normalize_or(self.line) * ((p.distance(q) - far) * 0.5).clamp(0., 0.15);
                p += axis;
                q -= axis;
            }
            (self.players[i].pos, self.players[j].pos) = (p, q);
        }
        let keep = |p: Vec2, from: Vec2| {
            self.ground.as_ref().map_or_else(|| (p.clamp_length_max(RADIUS), None), |g| g.keep(from, p, self.broken))
        };
        let kept: Vec<_> = self.players.iter().map(|p| keep(p.pos, p.stood)).collect();
        let stops: Vec<_> = self.players.iter().zip(&kept).map(|(p, k)| k.1.map(|s| (s, p.pos - p.stood))).collect();
        let back: Vec<_> = self.players.iter().zip(&kept).map(|(p, k)| k.0 - p.pos).collect();
        let pairs: Vec<_> = self.players.iter().map(|p| tied(p) && tied(&self.players[p.foe])).collect();
        // (one with the back to a wall is not walked into)
        for &(i, j, to) in &touching {
            for (i, j, to) in [(i, j, to), (j, i, -to)] {
                self.players[j].pos += to * back[i].dot(to).max(0.);
            }
        }
        for (i, p) in self.players.iter_mut().enumerate() {
            p.pos += back[i];
            if touching.iter().any(|t| t.0 == i || t.1 == i) {
                p.pos = keep(p.pos, p.stood).0;
            }
            if pairs[i] {
                // (both by what the one of them needs who needs more)
                let (first, other) = (back[i.min(p.foe)], back[i.max(p.foe)]);
                p.pos += if first.length() > other.length() { first } else { other } - back[i];
                p.pos = keep(p.pos, p.stood).0;
            }
            p.stood = p.pos;
            p.floor = self.ground.as_ref().map_or(0., |g| g.height(p.pos));
        }
        // the picture turns with the players, but not round when one passes the other
        let (a, b) = if n == 2 { (0, 1) } else { self.apart() };
        let between = self.players[b].pos - self.players[a].pos;
        let now = between.normalize_or(self.line);
        let now = if now.dot(self.line) < 0. { -now } else { now };
        if between.length() > 0.4 && !tied(&self.players[a]) {
            self.line = self.line.lerp(now, if n == 2 { 0.2 } else { 0.03 }).normalize_or(self.line);
        }
        for (i, stop) in stops.into_iter().enumerate() {
            if let Some((stop, way)) = stop {
                self.slam(all, i, stop, way);
            }
        }
    }

    /// The two of those who still stand that are the farthest apart.
    fn apart(&self) -> (usize, usize) {
        let up: Vec<_> = (0..self.players.len()).filter(|&i| self.players[i].hp > 0).collect();
        let pairs = up.iter().flat_map(|&i| up.iter().filter(move |&&j| j > i).map(move |&j| (i, j)));
        let far = |p: &(usize, usize)| self.players[p.0].pos.distance(self.players[p.1].pos);
        let last = up.first().copied().unwrap_or(0);
        pairs.max_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or((last, last))
    }

    /// By the one who hit them last.
    fn hurt(&mut self, j: usize, damage: u16) {
        let least = u16::from(self.mode == Mode::Practice);
        let b = &mut self.players[j];
        b.hp = b.hp.saturating_sub(damage).max(least);
        // (half of what one loses can come back)
        b.rest = b.rest.min(b.hp + (self.rules.life - b.hp.min(self.rules.life)) / 2);
        b.chain = 0;
        self.quiet = 0;
        let by = self.players[j].by;
        let a = &mut self.players[by];
        a.combo = if a.chain > 0 { a.combo.saturating_add(1) } else { 1 };
        a.chain = 50;
    }

    /// Player i starts throw or hold `action`; player j suffers the action after it.
    fn throw(&mut self, all: &[Fighter], i: usize, j: usize, action: u16) -> bool {
        self.throws(all, i, j, action, None)
    }
    /// `pair`: with the motions of this one of the fighter's throws with partners.
    fn throws(&mut self, all: &[Fighter], i: usize, j: usize, action: u16, pair: Option<usize>) -> bool {
        let f = &all[self.players[i].fighter];
        let wall = self.walled(all, i, j, action, pair);
        let action = wall.as_ref().map_or(action, |w| w.0.1);
        let what = f.action(action);
        let list = if what.2 == state::HELD { &f.holds } else { &f.throws };
        let [motion, victim] = [action, action + 1].map(|n| f.motion(n, pair));
        let Some(pair) = list.get(usize::from(what.3)) else { return false };
        if !f.has(motion) || !f.has(victim) {
            return false;
        }
        let scale = match self.players[j].counter(all, self.players[i].face) {
            Counter::High => 1.5,
            Counter::Plain => 1.25,
            _ => 1.,
        };
        let Ok([a, b]) = self.players.get_disjoint_mut([i, j]) else { return false };
        (a.foe, b.foe, b.by) = (j, i, i);
        a.play(all, Throw, motion);
        (a.action, a.since) = (action, 0);
        if let Some((_, way, stop, _)) = wall.as_ref().filter(|w| w.0.5) {
            // (what lay at an angle to the wall before is square to it now)
            a.face = Vec2::from_angle(way.angle_to(-stop.out)).rotate(a.face);
        }
        // both motions are in the attacker's space, and with the same side to the left
        let side = if a.mirrored { -1. } else { 1. };
        let place = a.pos - ground(a.face, side * f.root(a.motion, 0).x, f.root(a.motion, 0).z);
        b.was = Some(b.seen(all));
        (b.lent, b.doing, b.action, b.motion, b.frame, b.fresh) =
            (Some(a.fighter), Thrown, NONE, victim, f.begin(victim), 0);
        b.sides(a.mirrored);
        b.leaned = true;
        let root = f.root(victim, 0);
        b.face = a.face;
        b.pos = place + ground(a.face, side * root.x, root.z + pair.apart);
        (b.height, b.rise, b.juggled, b.lie) = (0., 0., 0, 0);
        if let Some((w, _, stop, at)) = &wall {
            if w.3 > 0. {
                let by = stop.out * (w.3 - (b.pos - *at).dot(stop.out));
                (a.pos, b.pos) = (a.pos + by, b.pos + by);
            }
            b.against = stop.thing;
        }
        (b.left, b.pace, b.part, b.still, b.heard, b.stun) = (NONE, 1., 0., 0, -1, None);
        // the victim's script has when each part of the damage is felt; what it has no frame for comes with the last
        let mut frames: Vec<u16> = f.script(victim).into_iter().flat_map(|s| s.of(op::HURT)).map(|o| o.0).collect();
        frames.truncate(pair.damage.len());
        let last = frames.last().copied().unwrap_or(f.length(victim).saturating_sub(1));
        let frames = frames.into_iter().chain(std::iter::repeat(last));
        b.owed = pair.damage.iter().map(|&d| scaled(d, scale)).zip(frames).collect();
        (self.think[i], self.think[j]) = (20, 20);
        true
    }

    /// For the tests: player 0 throws player 1 with `action` from close by, with the partner if they do that.
    #[cfg(test)]
    pub fn throw_now(&mut self, all: &[Fighter], action: u16) -> bool {
        self.players[1].pos = self.players[0].pos + self.players[0].face;
        self.players[1].face = -self.players[0].face;
        self.throw_together(all, 0, 1, action)
    }
    /// In a tag battle, throw `action` of player i on player j becomes one with the partner, if those two have one for it.
    fn throw_together(&mut self, all: &[Fighter], i: usize, j: usize, action: u16) -> bool {
        if self.mode != Mode::Tag || self.help.is_some() {
            return false;
        }
        let Some(&w) = self.bench[i].iter().find(|w| w.hp > 0) else { return false };
        let lent = self.players[i].fighter;
        let (f, g) = (&all[lent], &all[w.fighter]);
        let fits = |p: &Paired| p.from == action && p.with.as_ref().is_none_or(|id| *id == g.id);
        let Some(k) = f.paired.iter().position(fits) else { return false };
        let p = &f.paired[k];
        let far = p.apart + if p.mate.is_none() { g.aid.map_or(0., |a| a.0) } else { 0. };
        if (p.mate.is_none() && g.aid.is_none()) || !self.throws(all, i, j, p.act, Some(k)) {
            return false;
        }
        let (a, b) = (&self.players[i], &self.players[j]);
        let keep = |to: Vec2| self.ground.as_ref().map_or(to, |g| g.keep(b.pos, to, self.broken).0);
        let mut mate = Player {
            pick: w.pick,
            hp: w.hp,
            rest: w.rest,
            ..Player::new(i, a.team, w.fighter, keep(b.pos - a.face * far))
        };
        (mate.foe, mate.by, mate.right, mate.stood, mate.face) = (j, j, a.right, mate.pos, a.face);
        mate.floor = self.ground.as_ref().map_or(a.floor, |g| g.height(mate.pos));
        let run = match p.mate {
            Some(n) => {
                // (the one at a wall has the three in a row)
                let n = if a.action == p.act { n } else { a.action + 2 };
                let motion = Some(f.motion(n, Some(k))).filter(|&m| m != f.action(n).0);
                let Some(motion) = motion.or_else(|| f.next_motion(b.motion)) else { return true };
                mate.play(all, Throw, motion);
                (mate.lent, mate.frame) = (Some(lent), f.begin(motion));
                mate.sides(a.mirrored);
                // (where they come from is in the second frame: the first is of nothing)
                mate.advance(all, a.face, false, 0.);
                None
            }
            None => {
                // to where their own throw begins with the other where they are at the end of this one
                let act = g.aid.map_or(common::STANCE, |a| a.1);
                let ticks = f.length(a.motion).min(f.length(b.motion)).saturating_sub(1).max(1);
                let [from, to] = [0, ticks].map(|n| f.root(b.motion, n));
                let [mine, theirs] = [act, act + 1].map(|n| g.root(g.motion(n, None), 0));
                let apart = g.throws.get(usize::from(g.action(act).3)).map_or(1., |t| t.apart);
                let side = if a.mirrored { -1. } else { 1. };
                let to = b.pos + ground(a.face, side * (to.x - from.x), to.z - from.z)
                    - ground(a.face, theirs.x - mine.x, theirs.z - mine.z + apart);
                mate.act(all, Step, common::RUN);
                Some(((to - mate.pos) / f32::from(ticks), ticks))
            }
        };
        mate.was = None;
        // (it may be the one who just ran out)
        self.leaving = None;
        self.help = Some(Help { player: mate, side: i, pair: k, run });
        true
    }
    /// The tick of a partner in a throw: at its end they are the one who fights.
    fn helps(&mut self, all: &[Fighter]) {
        let Some(mut h) = self.help.take() else { return };
        let i = h.side;
        let j = self.players[i].foe;
        let from = h.player.pos;
        if let Some((by, left)) = &mut h.run {
            h.player.frame = (h.player.frame + 1) % all[h.player.fighter].length(h.player.motion).max(1);
            h.player.pos += *by;
            *left -= 1;
        } else {
            h.player.advance(all, h.player.face, false, 0.);
        }
        if let Some(g) = &self.ground {
            h.player.pos = g.keep(from, h.player.pos, self.broken).0;
            h.player.floor = g.height(h.player.pos);
        }
        h.player.stood = h.player.pos;
        // (what is heard of them comes from the place of who fights)
        std::mem::swap(&mut self.players[i], &mut h.player);
        self.script(all, i);
        std::mem::swap(&mut self.players[i], &mut h.player);
        let over = h.run.map_or(h.player.doing != Throw, |r| r.1 == 0);
        if !over && self.players[i].doing == Throw {
            self.help = Some(h);
            return;
        }
        let Some(at) = self.bench[i].iter().position(|w| w.pick == h.player.pick) else { return };
        let w = self.bench[i].remove(at);
        (h.player.hp, h.player.rest) = (w.hp, w.rest);
        let old = std::mem::replace(&mut self.players[i], h.player);
        let (thrower, ends) = (old.fighter, h.run.is_some());
        let away = -old.face;
        self.leaves(all, i, old, away);
        let g = &all[self.players[i].fighter];
        if self.players[j].doing != Thrown {
            return;
        }
        if ends {
            // (their place is that of the throw as it is)
            let p = &mut self.players[i];
            p.other ^= p.foot(all);
            if let Some((_, act, row)) = g.aid
                && self.throw(all, i, j, act)
                && let Some(t) = g.throws.get(row)
            {
                // (as much as the disc says of the one it has no motions for)
                let b = &mut self.players[j];
                let last = b.owed.last().map_or(0, |o| o.1);
                let when: Vec<_> =
                    b.owed.iter().map(|o| o.1).chain(std::iter::repeat(last)).take(t.damage.len()).collect();
                b.owed = t.damage.iter().copied().zip(when).collect();
            }
        } else if let Some(n) = all[thrower].paired.get(h.pair).and_then(|p| p.then)
            && let Some(k) = g.paired.iter().position(|p| p.act == n && p.with.as_ref() == Some(&all[thrower].id))
        {
            self.throws(all, i, j, n, Some(k));
        }
    }

    /// What becomes of throw `action` of player i at the wall next to player j, if it is one of those: the way there,
    /// the wall, and the point of it.
    fn walled<'a>(
        &self,
        all: &'a [Fighter],
        i: usize,
        j: usize,
        action: u16,
        pair: Option<usize>,
    ) -> Option<(&'a Walled, Vec2, Stop, Vec2)> {
        let (g, a, b) = (self.ground.as_ref()?, &self.players[i], &self.players[j]);
        let f = &all[a.fighter];
        let what = f.action(action);
        let (reach, turn) = if what.2 == state::HELD { &f.holds } else { &f.throws }.get(usize::from(what.3))?.wall?;
        let turn = turn as f32 / 32768. * PI;
        let side = if a.side(all, f.motion(action, pair)).1 { -1. } else { 1. };
        let way = ground(a.face, side * turn.sin(), turn.cos());
        let (far, stop) = g.ahead(b.pos, way, reach, self.broken)?;
        // (0x1555: not a glancing one; and nothing to be thrown at where one would fall)
        if way.dot(-stop.out) < 0.866 || (stop.edge() && g.falls.is_some()) {
            return None;
        }
        let fits = |w: &&Walled| {
            w.0 == action && (w.2 == 0. || far <= w.2) && (w.4 || stop.stone) && f.has(f.motion(w.1, pair))
        };
        Some((f.walled.iter().find(fits)?, way, stop, b.pos + way * far))
    }

    fn contact(&mut self, all: &[Fighter]) -> Event {
        let mut event = Event::None;
        let before = self.players.clone();
        let tied = |p: &Player| matches!(p.doing, Throw | Thrown);
        for (i, j) in (0..before.len()).flat_map(|i| self.enemies(i).map(move |j| (i, j))).collect::<Vec<_>>() {
            let (a, b) = (&before[i], &before[j]);
            let f = &all[a.fighter];
            let now = &self.players[i];
            // (caught by another just now, or done with the one before; or that one is caught)
            if now.doing != a.doing || now.struck != a.struck || (tied(&self.players[j]) && !tied(b)) {
                continue;
            }
            // (who is beaten while others fight on is left alone)
            if b.hp == 0 && before.len() > 2 {
                continue;
            }
            let gap = a.pos.distance(b.pos);
            match a.doing {
                Attack | JumpAttack => {
                    if b.untouchable() {
                        continue;
                    }
                    if let Some((bit, parts)) = a.strikes(f)
                        && let Some(at) = touch(all, a, b, parts)
                    {
                        event = self.strike(all, [i, j], a, b, at, bit, event);
                    }
                }
                Grab => {
                    if a.reaches(f)
                        && gap < REACH
                        && b.height == 0.
                        && !b.untouchable()
                        && b.doing != Hit
                        && b.doing != Blocked
                    {
                        self.players[i].struck = 1;
                        if let Some(n) = a.catches(f, b)
                            && (self.throw_together(all, i, j, n) || self.throw(all, i, j, n))
                        {
                            event = Event::Hit(j);
                        }
                    }
                }
                Stomp => {
                    let what = f.action(a.action);
                    if a.struck == 0
                        && a.frame >= f.frames(a.action)[0]
                        && b.doing == Down
                        && b.lie < 200
                        && gap < STAMP
                        && let Some(s) = f.stomps.get(usize::from(what.3))
                    {
                        self.stamp(all, [i, j], s);
                        event = Event::Hit(j);
                    }
                }
                _ => {}
            }
        }
        self.space(all);
        event
    }

    /// Player i's attack `s` on player j, who lies.
    fn stamp(&mut self, all: &[Fighter], [i, j]: [usize; 2], s: &Stomp) {
        self.players[i].struck = 1;
        let b = &self.players[j];
        let g = &all[b.fighter];
        let (turn, hips) = b.bones(all)[2];
        let act = s.victim[usize::from((turn * Vec3::Z).y <= 0.)];
        self.players[j].by = i;
        self.hurt(j, s.damage.iter().sum());
        self.puff(Fx::Hit(1), hips);
        if act != NONE && g.has(g.action(act).0) {
            self.players[j].act(all, Down, act);
        }
    }

    /// Attack of `a` on `b` (both as they were), players i and j, at `at`.
    #[allow(clippy::too_many_arguments)]
    fn strike(
        &mut self,
        all: &[Fighter],
        [i, j]: [usize; 2],
        a: &Player,
        b: &Player,
        at: Vec3,
        bit: u32,
        none: Event,
    ) -> Event {
        let (f, g) = (&all[a.fighter], &all[b.fighter]);
        let Some(attack) = f.attack(a.action) else { return none };
        self.players[j].by = i;
        if b.holds(all, a)
            && let Some(n) = caught(g, b.action, attack.hold)
        {
            self.players[j].face = -a.face;
            if self.throw(all, j, i, n) {
                self.word = Some(("HOLD", 60, j));
                return Event::Hit(i);
            }
        }
        // (nobody is beaten in practice)
        let hp = (self.mode != Mode::Practice).then_some(self.players[j].hp);
        let Some(blow) = blow(all, a, b, hp) else { return none };
        self.players[i].struck |= bit;
        let p = &mut self.players[j];
        if blow.guarded {
            p.react(all, Blocked, blow.reaction, blow.ticks);
            (p.low, p.face, p.countered) = (blow.low, -a.face, false);
            p.sides(blow.mirrored);
            self.puff(Fx::Guard, at);
            return none;
        }
        let counter = blow.kind.any();
        if counter {
            self.word = Some((if blow.kind == Counter::Plain { "COUNTER" } else { "HI COUNTER" }, 60, i));
        }
        self.hurt(j, blow.damage);
        self.players[j].countered = counter;
        let r = blow.reaction;
        let from = if blow.theirs { f } else { g };
        if !from.has(r.0) {
            return none;
        }
        let p = &mut self.players[j];
        p.react(all, Hit, r, blow.ticks);
        if blow.theirs {
            (p.lent, p.frame) = (Some(a.fighter), from.begin(r.0));
        }
        p.sides(blow.mirrored);
        p.met = p.pos;
        p.stun = (r.1 == state::STUN).then_some((blow.stun.0, blow.stun.1, if r.2 == 255 { 7 } else { r.2.into() }));
        p.face = if blow.behind { a.face } else { -a.face };
        if let Some(l) = blow.launch {
            p.doing = Fall;
            (p.height, p.rise, p.drift, p.pull) = (l.height, l.rise, l.drift, l.pull);
            if p.juggled == 0 {
                p.began = blow.kind;
            }
            p.juggled += 1;
        }
        self.puff(hit(blow.damage), at);
        // some go on by themselves when they hit
        if attack.next != NONE && f.has(f.action(attack.next).0) {
            self.players[i].start(all, attack.next);
        }
        Event::Hit(j)
    }

    fn next_round(&mut self) {
        let mut next = if self.mode == Mode::Team {
            self.next_bout()
        } else {
            // (each side begins with who it began the match with)
            let waits = self.bench.iter().flatten().map(|w| (w.pick, w.fighter));
            let mut all: Vec<_> = self.players.iter().map(|p| (p.pick, p.fighter)).chain(waits).collect();
            all.sort_unstable();
            Self::new(self.mode, &all.into_iter().map(|a| a.1).collect::<Vec<_>>(), self.rules)
        };
        (next.wins, next.com) = (self.wins, self.com);
        next.round = self.round.saturating_add(1);
        next.seed = self.seed;
        (next.broken, next.blows) = (self.broken, std::mem::take(&mut self.blows));
        let ground = self.ground.take();
        *self = next;
        if let Some(g) = ground {
            self.stand(g);
        }
    }

    /// Of a team battle: whoever lost goes, the next of their side comes; the winner stays with the life they have.
    fn next_bout(&mut self) -> Self {
        let won = self.winner();
        let mut next = Self::new(self.mode, &[self.players[0].fighter, self.players[1].fighter], self.rules);
        for side in 0..2 {
            let p = &mut next.players[side];
            (p.pick, p.hp) = (self.players[side].pick, self.players[side].hp);
            if won != Some(side)
                && let Some(w) = self.bench[side].first().copied()
            {
                self.bench[side].remove(0);
                (p.pick, p.fighter, p.hp) = (w.pick, w.fighter, w.hp);
            }
        }
        next.bench = std::mem::take(&mut self.bench);
        next
    }
    /// Side `i` of a tag battle changes places: the partner leaps in, the other runs out and gets their breath back.
    pub fn swap(&mut self, all: &[Fighter], i: usize) -> bool {
        let Some(at) = self.bench[i].iter().position(|w| w.hp > 0) else { return false };
        let w = self.bench[i].remove(at);
        let old = &self.players[i];
        let away = (old.pos - self.players[old.foe].pos).normalize_or(if i == 0 { -self.line } else { self.line });
        // (behind where the other stood, and on the floor there)
        let want = old.pos + away * 0.5;
        let pos = self.ground.as_ref().map_or(want, |g| g.keep(old.pos, want, self.broken).0);
        let mut new = Player { pick: w.pick, hp: w.hp, rest: w.rest, ..Player::new(i, old.team, w.fighter, pos) };
        (new.foe, new.by, new.right, new.stood) = (old.foe, old.by, old.right, pos);
        new.face = -away;
        new.floor = self.ground.as_ref().map_or(old.floor, |g| g.height(pos));
        new.act(all, Jump, common::LEAP);
        (new.frame, new.heard, new.was) = (63, 63, None);
        (new.height, new.rise, new.pull) = (2.6, -0.1, PLAIN);
        let old = std::mem::replace(&mut self.players[i], new);
        self.leaves(all, i, old, away);
        true
    }
    /// `old` of side i goes to the bench, `away` from the others.
    fn leaves(&mut self, all: &[Fighter], i: usize, mut old: Player, away: Vec2) {
        self.bench[i].push(Waiting { pick: old.pick, fighter: old.fighter, hp: old.hp, rest: old.rest });
        if old.hp > 0 {
            old.act(all, Step, common::RUN);
            old.height = 0.;
        }
        old.face = away;
        self.leaving = Some((old, GOES));
        self.wait[i] = AGAIN;
    }
    /// The benches' tick: who asks for the partner, whose partner has to come, and what those who wait get back.
    fn tag(&mut self, all: &[Fighter], pads: [u16; 4]) {
        for i in 0..2 {
            self.wait[i] = self.wait[i].saturating_sub(1);
            for w in &mut self.bench[i] {
                if w.hp > 0 && w.hp < w.rest && self.ticks.is_multiple_of(BREATH) {
                    w.hp += 1;
                }
            }
            let p = &self.players[i];
            let guard = pads[i] & (button::TARGET | button::SHOULDERS.iter().sum::<u16>()) != 0;
            let held = pads[i] & 15 | if guard { 4 } else { 0 };
            let new = held & !self.pressed[i];
            self.pressed[i] = held;
            let fell = p.hp == 0 && matches!(p.doing, Down | Free) && self.players[1 - i].doing != Throw;
            // (the computer does when the partner is much better off)
            let better = self.bench[i].iter().any(|w| w.hp > p.hp.saturating_mul(2));
            let asks = if self.com[i] {
                p.doing == Free && p.hp > 0 && better && p.pos.distance(self.players[1 - i].pos) > 1.8
            } else {
                new != 0
                    && self.pressed[i] & TAG == TAG
                    && p.hp > 0
                    && matches!(p.doing, Free | Step | Attack)
                    && p.struck == 0
                    && p.frame < 12
            };
            if fell || (asks && self.wait[i] == 0) {
                self.swap(all, i);
            }
        }
        if let Some((p, left)) = &mut self.leaving {
            *left -= 1;
            if p.hp > 0 {
                p.frame += 1;
                let long = p.from(all).length(p.motion).max(1);
                p.frame %= long;
                let to = p.pos + p.face * 0.09;
                if let Some(g) = &self.ground {
                    let (at, stop) = g.keep(p.pos, to, self.broken);
                    (p.pos, p.floor) = (at, g.height(at));
                    // (at a wall there is no further)
                    *left = if stop.is_some() { (*left).min(6) } else { *left };
                } else {
                    p.pos = to;
                }
            }
            if *left == 0 {
                self.leaving = None;
            }
        }
    }

    /// After `Event::Drop`: the one who fell lies in the arena below, the others come after them.
    pub fn land(&mut self, all: &[Fighter], g: Arc<Ground>, damage: u16) {
        let Phase::Drop(i, _) = self.phase else { return };
        self.phase = Phase::Play;
        let sign = g.things.iter().find(|t| t.kind == LETTER);
        // (the camera comes down looking along the street)
        let line = if sign.is_some() { Vec2::NEG_Y } else { g.line };
        // (round the one who fell; on the street beside them, as the camera looks along it)
        let first = if sign.is_some() { [1., 0., -1.] } else { [0., 0.9, -0.9] };
        let (after, mut ways) = (self.after(i), first.into_iter());
        let mut order: Vec<_> = (0..self.players.len()).collect();
        order.sort_by_key(|&k| k != after);
        for k in order {
            let p = &mut self.players[k];
            if k != i && p.hp == 0 {
                p.gone = true;
                continue;
            }
            let way = if k == i { -line } else { Vec2::from_angle(ways.next().unwrap_or(0.)).rotate(line) };
            let along = if k == i { 0. } else { 1.9 };
            p.pos = g.keep(g.start, g.start + way * along, 0).0;
            (p.stood, p.floor) = (p.pos, g.height(p.pos));
            (p.was, p.height, p.rise, p.drift, p.pull) = (None, LOW_AIR, -0.15, Vec2::ZERO, PLAIN);
            p.face = if k == i { p.face } else { -way };
            if k == i {
                // (past the sign they still go over as they went through the window)
                let behind = usize::from(p.face.dot(self.edge.1) < 0.);
                let (list, face) = if sign.is_none() {
                    (common::FELL, -way)
                } else {
                    (common::EDGE[behind], if behind == 1 { line } else { -line })
                };
                p.face = face;
                if let Some(r) = all[p.fighter].reaction(list).filter(|r| all[p.fighter].has(r.0)) {
                    p.react(all, Fall, r, None);
                    // (the blow was heard up there)
                    p.heard = 0;
                    if sign.is_none() {
                        // (so that the last of their turns brings them down flat)
                        p.frame = all[p.fighter].length(r.0).saturating_sub(DOWN_IN);
                    }
                }
                // (nobody is beaten by a fall)
                p.hp = p.hp.saturating_sub(damage).max(1);
            } else {
                Self::comes(all, p);
                // (out of sight until then)
                (p.height, p.rise, p.pull) = (AWAIT, 0., HANGS);
                if sign.is_some() {
                    // (nobody saw them leap after the one in the window: they are heard)
                    (p.frame, p.heard) = (8, 8);
                }
            }
            if k == i && sign.is_some() {
                (p.rise, p.pull) = (0., HANGS);
            }
        }
        self.line = line;
        self.leaving = None;
        self.help = None;
        self.puffs.clear();
        self.past.clear();
        self.camera.cut();
        (self.broken, self.blows) = (0, vec![]);
        // (from roof to roof there is no wall to come down)
        let again = g.falls.as_ref().is_some_and(|f| self.ground.as_ref().is_some_and(|g| f.to.contains(&g.id)));
        let now = if sign.is_some() { PANE } else { DEBRIS };
        let comes: Vec<_> = (0..g.things.len()).filter(|&k| g.things[k].kind == now && !again).collect();
        (self.sunk, self.fell) = (sign.map(|_| 0), Some(i));
        self.ground = Some(g);
        comes.into_iter().for_each(|k| self.smash(k));
        // (the first one is there at once)
        self.sinks(all);
        // (the first picture there is seen from there)
        self.film(all);
    }
    /// Who leaps first after player i: who threw them down, if they still stand.
    fn after(&self, i: usize) -> usize {
        let by = self.players[i].by;
        let up = |j: usize| j != i && self.players[j].hp > 0;
        if up(by) { by } else { (0..self.players.len()).find(|&j| up(j)).unwrap_or(by) }
    }
    /// Whether one falls out of a window of the tower, from where there is another way down too.
    fn window(&self) -> bool {
        let two = |g: &Arc<Ground>| g.falls.as_ref().is_some_and(|f| f.to.len() > 1) && g.panel(self.edge.0).is_some();
        self.ground.as_ref().is_some_and(two)
    }
    /// How much the way over the edge is the way to `to`, -1 to 1.
    pub fn heads(&self, to: Vec2) -> f32 {
        (self.edge.0 - to).normalize_or_zero().dot(self.edge.1)
    }
    /// Whether one falls where no wall bursts.
    pub fn inside(&self) -> bool {
        matches!(self.phase, Phase::Drop(..)) && self.ground.as_ref().is_some_and(|g| g.panel(self.edge.0).is_none())
    }
    /// How far player j is over the edge (1: clear of it).
    fn past(&self, j: usize) -> f32 {
        ((self.edge.0 - self.players[j].pos).dot(self.edge.1) / 1.5).clamp(0., 1.)
    }
    /// The camera's next tick.
    fn film(&mut self, all: &[Fighter]) {
        let ground = self.ground.as_deref();
        // (among more than two, those who still stand)
        let few = self.players.len() == 2;
        let mut shown: Vec<_> = self.players.iter().filter(|p| few || p.hp > 0).collect();
        let (a, b) = if few { (0, 1) } else { self.apart() };
        let mid = (self.players[a].pos + self.players[b].pos) * 0.5;
        // (the partner in a throw, once they are there)
        shown.extend(self.help.iter().map(|h| &h.player).filter(|p| p.pos.distance(mid) < 2.));
        let floor = ground.map_or(0., |g| g.height(mid));
        let head = |p: &Player| p.bones(all)[1].1.y;
        // (who is upside down has the head lowest)
        let low = |p: &Player| p.bones(all).iter().map(|b| b.1.y).fold(f32::MAX, f32::min) - 0.1;
        let high = |p: &Player| p.bones(all).iter().map(|b| b.1.y).fold(f32::MIN, f32::max) + 0.1;
        let mut s = Shot {
            mid,
            alone: None,
            at: shown.iter().map(|p| p.pos).collect(),
            line: self.line,
            floor,
            low: shown.iter().map(|p| low(p) - floor).fold(f32::MAX, f32::min).max(0.),
            // (who leaps down comes into the picture from above)
            top: shown.iter().map(|p| if p.action == common::LEAP { 0. } else { high(p) - floor }).fold(1.7, f32::max),
            turn: 0.,
            zoom: 1.,
            high: 0.,
        };
        if let Phase::Drop(i, _) = self.phase {
            // (out of the tower's window one is seen from where the fight was)
            if self.window() {
                return;
            }
            let after = self.after(i);
            let p = &self.players[after];
            let above = Vec3::new(p.pos.x, p.floor + p.height, p.pos.y);
            let (edge, out) = self.edge;
            let way = (edge - out * 6. - p.pos).normalize_or(-out);
            let past = self.past(after);
            self.camera.over(above, p.floor, way, self.players[i].bones(all)[2].1, past, ground);
            return;
        }
        if let Some(t) = self.sunk {
            self.camera.below(t);
            return;
        }
        match self.phase {
            Phase::Intro(i, n) => {
                let p = &self.players[i];
                let at = Vec3::new(p.pos.x, p.floor + CHEST, p.pos.y);
                self.camera.show(at, p.floor, p.face, &INTROS[i % 2..=i % 2], n.into(), ground);
                return;
            }
            // comes down to them
            // (from who was introduced last it flies to them)
            Phase::Ready(_) if self.met => {}
            Phase::Ready(n) => {
                let far = 0.5 - 0.5 * (std::f32::consts::PI * f32::from(n) / f32::from(READY)).cos();
                (s.turn, s.zoom, s.high) = (0.8 * far, 1. + 0.6 * far, 1.2 * far);
            }
            Phase::Replay(n) => {
                // (it stands where it is and turns after them, most of all after who won)
                let won = self.players.iter().position(|p| Some(p.team) == self.won).unwrap_or(0);
                let hips = |i: usize| self.players[i].bones(all)[0].1;
                if self.camera.watch(hips(won).lerp(hips(self.players[won].foe), 0.3), ground) {
                    return;
                }
                let (at, last) = (usize::from(n).saturating_sub(1), self.past.len());
                let (to, turn, zoom, high) = match at {
                    _ if at < SECOND => (SECOND, 0.5, 0.95, -0.4),
                    _ if at < self.blow() => (self.blow(), -0.7, 0.8, -0.5),
                    _ => (last, 0.3, 1.1, 0.1),
                };
                // (what is still to come until the next cut; at the end the last of it stays)
                let foe = self.players[won].foe;
                let from = at.min(last - 1);
                let part = self.past.range(from..to.clamp(from + 1, last)).step_by(6);
                let pairs: Vec<_> = part.map(|p| [won, foe].map(|i| p.players[i].pos)).collect();
                self.camera.beside(&pairs, turn, zoom, floor + high, s.line, ground);
                self.camera.target = hips(won).lerp(hips(foe), 0.3);
                return;
            }
            Phase::Result(n) if n >= POSE => {
                let won = self.winner();
                if let Some((i, k)) = self.shown.filter(|s| self.players[s.0].doing == Win) {
                    let w = &self.players[i];
                    self.camera.show(
                        w.bones(all)[1].1,
                        w.floor,
                        w.face,
                        &all[w.fighter].wins[k].shots,
                        w.frame.into(),
                        ground,
                    );
                    return;
                }
                if let Some(w) = self.players.iter().find(|p| Some(p.team) == won && p.doing == Win) {
                    // in front of the winner, a little to the side
                    let from = w.face.perp();
                    (s.mid, s.at, s.line, s.turn, s.zoom) = (w.pos, vec![w.pos], -from, 0.35, 0.75);
                    s.floor = w.floor;
                    let others = self.players.iter().filter(|p| !p.gone && p.hp > 0 && p.pos != w.pos);
                    s.alone = Some(others.map(|p| p.pos).collect());
                    s.top = head(w) - w.floor + 0.2;
                }
            }
            Phase::Result(_) => (s.zoom, s.high) = (0.8, -0.35),
            _ if few && self.players.iter().any(|p| p.doing == Throw) => (s.turn, s.zoom) = (0.5, 0.85),
            _ => {}
        }
        let swings = match self.phase {
            Phase::Ready(n) if self.met && self.round == 1 && n > READY - SWING => READY - n,
            _ => SWING,
        };
        if swings < SWING {
            self.camera.cut();
        }
        self.camera.follow(&s, ground);
        if swings < SWING {
            let part = f32::from(swings) / f32::from(SWING);
            self.camera.swing(self.from, self.players[0].pos, part);
        }
        if s.line == self.line && self.camera.swap() {
            self.line = -self.line;
            self.turned = self.turned.map(|t| !t);
        }
    }

    /// Everybody says something first, who stands on the left last.
    pub fn introduce(&mut self, all: &[Fighter]) {
        if matches!(self.phase, Phase::Ready(_)) && self.mode != Mode::Demo {
            self.introduces(all, self.players.len());
        }
    }
    /// The next one before player i.
    fn introduces(&mut self, all: &[Fighter], i: usize) {
        for p in &mut self.players {
            if p.doing == Win {
                p.act(all, Free, common::STANCE);
            }
        }
        (self.words, self.met) = (None, true);
        self.phase = match (0..i).rev().find(|&i| self.show(all, i, false)) {
            Some(i) => Phase::Intro(i, 0),
            None => {
                self.from = (self.camera.eye, self.camera.target);
                Phase::Ready(READY)
            }
        };
    }
    /// Player i poses and speaks, to one of those they fight if they have something for them.
    fn show(&mut self, all: &[Fighter], i: usize, won: bool) -> bool {
        let f = &all[self.players[i].fighter];
        let list = if won { &f.wins } else { &f.intros };
        let foes: Vec<_> = self.enemies(i).map(|j| all[self.players[j].fighter].id.as_str()).collect();
        let of = |to: &dyn Fn(&Show) -> bool| (0..list.len()).filter(|&k| to(&list[k])).collect::<Vec<_>>();
        let mut fit = of(&|s| s.foe.as_deref().is_some_and(|id| foes.contains(&id)));
        if fit.is_empty() {
            fit = of(&|s| s.foe.is_none());
        }
        self.shown = fit.get(self.random(fit.len())).map(|&k| (i, k));
        let show = self.shown.map(|s| &list[s.1]);
        self.words = show.and_then(|s| s.text.clone());
        let p = &mut self.players[i];
        p.play(all, Win, f.action(show.map_or(common::STANCE, |s| s.act)).0);
        (p.action, p.was) = (common::STANCE, None);
        if let (true, Some(s), Some(g)) = (won, show, &self.ground) {
            p.face = Camera::room(p.pos, p.face, &s.shots, g);
        }
        show.is_some()
    }
    /// Whether player p is in the picture: who is introduced and who has won are shown without the others who stand.
    pub fn seen(&self, p: &Player) -> bool {
        let shown = |i: usize| self.players[i].pick == p.pick;
        match self.phase {
            Phase::Intro(i, _) => shown(i),
            // (the camera comes from where the other one is)
            Phase::Ready(n) if self.met && self.round == 1 && n > READY - SWING / 2 => shown(0),
            Phase::Result(POSE..) => {
                p.hp == 0 || self.shown.is_none_or(|s| self.players[s.0].doing != Win || shown(s.0))
            }
            _ => true,
        }
    }
    /// The last blow is seen at half the speed.
    fn slow(&self) -> bool {
        matches!(self.phase, Phase::Result(1..SLOW)) && self.ticks.is_multiple_of(2) && !self.over()
    }
    fn present(&self) -> Arc<Past> {
        Arc::new(Past {
            players: self.players.clone(),
            leaving: self.leaving.clone(),
            bench: self.bench.clone(),
            help: self.help.clone(),
            puffs: self.puffs.clone(),
            cues: self.cues.clone(),
            broken: self.broken,
            blows: self.blows.clone(),
            shake: self.shake,
        })
    }
    fn set(&mut self, p: &Past) {
        (self.players, self.leaving, self.help) = (p.players.clone(), p.leaving.clone(), p.help.clone());
        // (who waits now may have fought then)
        self.bench = p.bench.clone();
        (self.puffs, self.broken, self.blows, self.shake) = (p.puffs.clone(), p.broken, p.blows.clone(), p.shake);
    }
    /// When the last blow comes in the replay, a moment before.
    fn blow(&self) -> usize {
        self.past.len().saturating_sub(usize::from(REPLAY) + 6)
    }
    /// On from what is shown.
    fn skip(&mut self, all: &[Fighter]) {
        match self.phase {
            Phase::Intro(i, _) => self.introduces(all, i),
            Phase::Replay(_) => {
                if let Some(p) = self.now.take() {
                    self.set(&p);
                }
                self.past.clear();
                self.camera.cut();
                self.phase = Phase::Result(REPLAY + 1);
            }
            _ => {}
        }
    }

    /// Into the arena, where its fights start.
    pub fn stand(&mut self, g: Arc<Ground>) {
        self.line = g.line;
        let n = self.players.len();
        for (i, p) in self.players.iter_mut().enumerate() {
            let place = self.mode.place(i, n, g.line);
            p.pos = if n == 2 { g.start + place } else { g.keep(g.start, g.start + place, self.broken).0 };
            p.face = if n == 2 || self.mode == Mode::Free { -place.normalize_or(g.line) } else { g.line };
            if self.mode == Mode::Teams && i % 2 == 1 {
                p.face = -g.line;
            }
            p.stood = p.pos;
            p.floor = g.height(p.pos);
        }
        self.ground = Some(g);
    }

    pub fn tick(&mut self, all: &[Fighter], input: &Input) -> Event {
        self.cues.clear();
        for p in &mut self.players {
            p.enter(all);
        }
        let key = |k| input.keys.iter().any(|v| v.1 == k);
        if self.mode == Mode::Demo {
            if !input.keys.is_empty() {
                return Event::Leave;
            }
        } else if self.paused {
            return self.pause(input);
        } else if matches!(self.phase, Phase::Intro(..) | Phase::Replay(_)) && key(Key::Start) {
            self.skip(all);
            return Event::None;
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
        let heads: Vec<_> = self.players.iter().map(|p| Player::sight(&p.seen(all))).collect();
        let slow = self.slow();
        for p in &mut self.players {
            p.leaned &= p.doing != Free;
            p.look(all, heads[p.foe]);
            if !slow {
                p.grimace(all, self.ticks);
            }
        }
        self.film(all);
        if matches!(self.phase, Phase::Play | Phase::Result(..REPLAY)) && self.mode != Mode::Practice && !self.slow() {
            let now = self.present();
            // (it starts on the floor)
            if self.players.iter().any(|p| p.height > 3.) {
                self.past.clear();
            }
            self.past.push_back(now);
            if self.past.len() > KEPT {
                self.past.pop_front();
            }
        }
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

    /// Player i's tick: what the pad asks for now, and the motion. `way`, `gap`: to the one they face.
    fn go_on(&mut self, all: &[Fighter], i: usize, way: Vec2, gap: f32, danger: bool, playing: bool) {
        let j = self.players[i].foe;
        let b = &self.players[j];
        let foe = &all[b.fighter];
        let a = &self.players[i];
        let f = &all[a.fighter];
        let opens = a.doing == Throw && f.goes_on(a.action).contains(&a.frame);
        // up is held a moment before the jump: commands with up are asked as if it had begun
        let Way { way: held, age, .. } = a.ring.way();
        let jumps = a.doing == Free && held & UP != 0;
        let now = Now {
            action: if jumps {
                common::JUMP[if held & AHEAD != 0 {
                    0
                } else if held & BACK != 0 {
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
            gap,
            foe: b.action,
            foe_frame: b.frame as i16,
            foe_state: foe.action(b.action).2,
            foe_down: b.doing == Down,
        };
        if playing
            && (a.doing != Hit || a.wakes(all))
            && let Some(n) = a.choose(f, &now, opens)
            && f.has(f.action(n).0)
        {
            if f.action(n).2 == state::THROW {
                // the next part of a throw, or one for somebody who lies
                if (opens && b.doing == Thrown) || (!opens && b.doing == Down && gap < REACH) {
                    self.throw(all, i, j, n);
                }
            } else if a.doing != Throw {
                self.players[i].start(all, n);
                self.players[i].face = way;
            }
        }
        let p = &mut self.players[i];
        let (was, fast) = (p.doing, p.rise);
        // (on the floor before the motion is: it sounds now)
        let script = p.from(all).script(p.motion);
        let thud = script.and_then(|s| s.of(op::FLOOR[1]).filter(|o| o.0 > 0).last());
        let thud = thud.map_or(Some(2), |o| (i32::from(o.0) > p.heard).then_some(o.1));
        p.advance(all, way, danger, gap);
        let dust = match (was, p.doing) {
            (Fall, Down | Hit) => Some(Fx::Body),
            (Jump | JumpAttack, Land) => Some(Fx::Land),
            (_, Step) if p.frame == 4 => Some(Fx::Step),
            _ => None,
        };
        if let (Fall, Down, Some(n)) = (was, p.doing, thud) {
            self.tread(i, 1, n);
        }
        if let Some(kind) = dust {
            self.dust(i, kind);
            if fast < -0.11 {
                self.shake = SHAKE;
            }
        }
        let count = self.players.len();
        let p = &mut self.players[i];
        p.chain = p.chain.saturating_sub(1);
        if p.chain == 0 {
            p.combo = 0;
        }
        // (and does not get up while the others fight on)
        if count > 2 && p.hp == 0 && p.doing == Free {
            p.turn_into(all, Down, common::LIE);
        }
        self.script(all, i);
    }

    fn step(&mut self, all: &[Fighter], input: &Input) -> Event {
        self.ticks = self.ticks.wrapping_add(1);
        // the last blow is seen at half the speed
        if self.slow() {
            return Event::None;
        }
        let held = input.pads.iter().fold(0, |all, p| all | p & 0xf);
        let pressed = held & !std::mem::replace(&mut self.held, held) != 0;
        if let Phase::Replay(n) = self.phase {
            let at = usize::from(n);
            let back = self.past.get(at).or(self.past.back().filter(|_| at < self.past.len() + HELD)).cloned();
            match back.filter(|_| !(pressed && n > 15)) {
                Some(p) => {
                    self.set(&p);
                    if at < self.past.len() {
                        self.cues = p.cues.iter().filter(|c| !matches!(c, Cue::Line(_))).copied().collect();
                    }
                    self.phase = Phase::Replay(n + 1);
                    if [0, SECOND, self.blow()].contains(&at) {
                        self.camera.cut();
                    }
                }
                None => self.skip(all),
            }
            return Event::None;
        }
        self.blows.iter_mut().for_each(|b| b.1 += 1);
        self.puffs.retain_mut(|p| {
            p.age += 1;
            p.age < p.kind.life()
        });
        self.shake = self.shake.saturating_sub(1);
        self.word = self.word.filter(|w| w.1 > 1).map(|w| (w.0, w.1 - 1, w.2));
        let playing = match self.phase {
            Phase::Replay(_) => false,
            Phase::Intro(i, n) => {
                self.phase = Phase::Intro(i, n + 1);
                if n >= INTRO || (pressed && n > 15) {
                    self.skip(all);
                    return Event::None;
                }
                for k in 0..self.players.len() {
                    let p = &mut self.players[k];
                    let last = all[p.fighter].length(p.motion);
                    p.frame = if k == i { (p.frame + 1).min(last - 1) } else { (p.frame + 1) % last };
                }
                self.script(all, i);
                return Event::None;
            }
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
                if n == REPLAY && self.left() < 2 && self.winner().is_some() && self.past.len() > 30 {
                    self.now = Some(self.present());
                    self.won = self.winner();
                    self.phase = Phase::Replay(0);
                    return Event::None;
                }
                let posing = self.players.iter().filter(|p| p.doing == Win);
                let long = posing.map(|p| all[p.fighter].length(p.motion)).max().unwrap_or(0).clamp(110, 600);
                if n >= POSE + long || (pressed && n > POSE + 20 && !self.finished()) {
                    if !self.finished() {
                        self.next_round();
                        return Event::None;
                    } else if self.mode == Mode::Demo {
                        return Event::Leave;
                    }
                }
                let left = self.left();
                let alone = self.alone();
                match (n, self.best()) {
                    (0, _) => self.cues.push(Cue::Line([line::DOUBLE, line::KO, line::TIME][left.min(2)])),
                    (POSE, None) if left > 1 || self.finished() => self.cues.push(Cue::Line(line::DRAW)),
                    (POSE, Some(1)) if alone && self.finished() => self.cues.push(Cue::Line(line::LOSE)),
                    (POSE, Some(_)) if self.finished() => self.cues.push(Cue::Line(line::WINNER)),
                    _ => {}
                }
                let won = self.winner().filter(|_| n >= POSE);
                for i in 0..self.players.len() {
                    let p = &self.players[i];
                    if Some(p.team) != won || p.doing != Free || p.hp == 0 {
                        continue;
                    }
                    // (one of a team is shown)
                    if self.players.iter().all(|p| p.doing != Win) {
                        self.show(all, i, true);
                    }
                }
                false
            }
            Phase::Play => true,
            Phase::Drop(i, n) => {
                self.players[i].fly(all, DEEP);
                self.script(all, i);
                for j in (0..self.players.len()).filter(|&j| j != i) {
                    if self.players[j].hp > 0 {
                        self.leap(all, j);
                        self.script(all, j);
                    }
                }
                self.phase = Phase::Drop(i, n + 1);
                let after = self.after(i);
                // (0x11B250: the wall bursts where the first goes through)
                if let Some(k) = self.ground.as_ref().and_then(|g| g.panel(self.edge.0)).filter(|_| self.past(i) > 0.)
                    && self.broken >> k & 1 == 0
                {
                    self.smash(k);
                }
                // the picture cuts to the arena below in the middle of the fall (at last also if the other does not come)
                let out = self.window() && self.blows.iter().any(|b| b.1 >= 20);
                // (deeper the arena's own roofs and rocks would hide them)
                let gone = self.players[after].height < -2. || self.players[i].height < -5. || n > 240 || out;
                return if gone { Event::Drop } else { Event::None };
            }
        };
        self.aim();
        let count = self.players.len();
        let mut pads = [0; 4];
        let mut given = input.pads.into_iter();
        for i in 0..if playing { count } else { 0 } {
            pads[i] = match self.players[i].hp {
                _ if !self.com[i] => given.next().filter(|_| i == 0 || self.mode != Mode::Practice).unwrap_or(0),
                0 if count > 2 => 0,
                _ => self.ai(all, i),
            };
        }
        if playing && self.mode == Mode::Tag {
            self.tag(all, pads);
        }
        let between: Vec<_> = self.players.iter().map(|p| self.players[p.foe].pos - p.pos).collect();
        let ways: Vec<_> = (0..count)
            .map(|i| between[i].normalize_or(if i.is_multiple_of(2) { self.line } else { -self.line }))
            .collect();
        for i in 0..count {
            // (who holds a direction while the camera changes sides goes on the same way)
            self.turned[i] &= pads[i] & (button::LEFT | button::RIGHT) != 0;
            let right = (ways[i].dot(self.line) > 0.) != self.turned[i];
            self.players[i].right = ways[i].dot(self.line) > 0.;
            self.players[i].read(pads[i], right);
        }
        for i in 0..count {
            let comes =
                |q: &Player| q.pos.distance(self.players[i].pos) < 2.4 && matches!(q.doing, Attack | JumpAttack);
            let danger = self.enemies(i).any(|j| comes(&self.players[j]));
            self.go_on(all, i, ways[i], between[i].length(), danger, playing);
        }
        self.helps(all);
        self.lies(all);
        // (the clock stands still)
        if playing && self.sinks(all) {
            return Event::None;
        }
        if !playing {
            self.space(all);
            return Event::None;
        }
        let event = self.contact(all);
        // (what a hit starts is heard at once)
        for i in 0..count {
            self.script(all, i);
        }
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
            if self.over() || self.left() < 2 {
                self.phase = Phase::Result(0);
                self.score();
                if let Some(i) = self.winner() {
                    return Event::Finish(i);
                }
            }
        }
        event
    }
}

/// What an attack does to the one it meets.
struct Blow {
    reaction: Reaction,
    /// It is one of the attacker's own; it is mirrored.
    theirs: bool,
    mirrored: bool,
    /// How long it keeps them busy; none: as long as the reaction's motion.
    ticks: Option<i16>,
    guarded: bool,
    /// They crouch; it comes from behind them.
    low: bool,
    behind: bool,
    kind: Counter,
    damage: u16,
    /// The damage of a stun so far, and whether a high counter began it.
    stun: (u16, bool),
    launch: Option<Launch>,
}
/// Off the feet: from how high above the motion, and how they fly and fall.
struct Launch {
    height: f32,
    rise: f32,
    drift: Vec2,
    pull: [f32; 4],
}
/// Attack of `a` on `b`, who has `hp` left (none: is never beaten).
fn blow(all: &[Fighter], a: &Player, b: &Player, hp: Option<u16>) -> Option<Blow> {
    let (f, g) = (&all[a.fighter], &all[b.fighter]);
    let attack = f.attack(a.action)?;
    let back = usize::from(a.face.dot(b.face) > 0.3);
    let hips = b.from(all).root(b.motion, b.frame).y;
    // whether the blow comes from the side that is the left one of who does not stand with the other foot ahead
    let left = (attack.side != 0).then(|| (attack.side == 1) != a.turned(all));
    let foot = b.foot(all);
    // (the reaction, whether it is the attacker's, and whether it is mirrored)
    let reaction = |k: usize| {
        let id = sided(*attack.reactions.get(k)?, k, left.map(|l| l != foot), b.height + hips);
        let theirs = id >= react::THEIRS;
        let r = if theirs { f } else { g }.reaction(id)?;
        let turns = left.filter(|_| r.4 && id >= react::PAIRS);
        Some((r, theirs, turns.map_or(foot, |l| !l)))
    };
    // how long the attacker is busy yet
    let [_, active, recovery, ..] = f.frames(a.action);
    let busy = |k: usize| (active + recovery) as i16 - 1 - attack.less[k];
    let guards = b.guarding() || b.doing == Blocked;
    let low = b.crouching() || (b.doing == Blocked && b.low);
    let kind = b.counter(all, a.face);
    let behind = back == 1;
    let of = |(reaction, theirs, mirrored)| Blow {
        reaction,
        theirs,
        mirrored,
        ticks: Some(busy(0)),
        guarded: true,
        low,
        behind,
        kind,
        damage: 0,
        stun: (0, false),
        launch: None,
    };
    if guards && !behind {
        let k = react::GUARD + if low { react::CROUCH } else { 0 };
        if let Some(r) = reaction(k).filter(|r| r.0.1 == state::GUARD) {
            return Some(of(r));
        }
    }
    let counter = kind.any();
    let air = b.airborne() || b.height > 0.1;
    let first = if air {
        react::AIR + back
    } else {
        back + if low { react::CROUCH } else { react::STAND } + if counter { react::COUNTER } else { 0 }
    };
    let mut r = reaction(first)?;
    let scale = match (air, kind) {
        (true, _) if b.juggled > 0 => match b.began {
            Counter::High => 0.75,
            Counter::Plain => 0.625,
            _ => 0.5,
        },
        (true, _) if counter => 1.5,
        (true, _) => 1.25,
        (_, Counter::Stunned) if b.stun.is_some_and(|s| s.1) => 0.6,
        (_, Counter::Stunned) => 0.5,
        (_, Counter::High) => 1.5,
        (_, Counter::Plain | Counter::Back) => 1.25,
        _ if low || behind => 1.25,
        _ => 1.,
    };
    let damage = scaled(attack.damage, scale);
    // the last blow throws off the feet, and too many in one stun
    let whose = |theirs: bool| if theirs { f } else { g };
    let falls = |&(r, theirs, _): &(Reaction, bool, bool)| {
        r.3 != 255 || whose(theirs).root(r.0, whose(theirs).length(r.0) - 1).y < LOW
    };
    let (sum, high) = b.stun.map_or((0, kind == Counter::High), |s| (s.0, s.1));
    let sum = sum + damage;
    if (hp.is_some_and(|hp| hp <= damage) || (r.0.1 == state::STUN && sum >= STUNNED[usize::from(high)]))
        && !falls(&r)
        && let Some(other) = reaction(react::AIR + back)
    {
        r = other;
    }
    // (the disc has no motion for some falls: they look like the usual one, and carry as far as they say)
    if !whose(r.1).has(r.0.0)
        && let Some(o) = g.reaction(common::FALLS[usize::from(air)])
    {
        r = (if r.0.3 == 255 { o } else { Reaction(o.0, r.0.1, r.0.2, r.0.3, false) }, false, r.2);
    }
    let hit = of(r);
    let (r, h) = (r.0, whose(r.1));
    // (light ones last as the attack says; stuns, spins and falls as their motions do)
    let light = r.1 == state::FALL && first < react::AIR && attack.reactions[first] < 0x40fa && r.3 == 255;
    let start = h.root(r.0, 0).y;
    // (some motions lie from their first frame: a launch lifts them)
    let launch = (air || start < LOW || r.3 != 255).then(|| {
        let launch = g.common.launches.get(usize::from(r.3)).copied().unwrap_or((0x2000, 0.075, 0));
        // the way it was hit turns the launch
        let (turn, more) = match (attack.turns, air) {
            (0 | 1, true) => (-10., 1.),
            (0, _) if low && counter => (7., 1.2),
            (0, _) if low || counter => (5., 1.15),
            (0, _) if behind => (1., 1.1),
            _ => (0., 1.),
        };
        let angle = launch.0 as f32 / 65536. * std::f32::consts::TAU + f32::to_radians(turn);
        let speed = launch.1 * more * g.weight;
        Launch {
            height: (b.height + hips - start).max(0.),
            rise: speed * angle.sin(),
            drift: a.face * speed * angle.cos(),
            pull: g.common.gravities.get(launch.2).copied().filter(|p| p[1] > 0.).unwrap_or(PLAIN),
        }
    });
    let ticks = light.then(|| busy(1) + if counter { 3 } else { 0 });
    Some(Blow { ticks, guarded: false, damage, stun: (sum, high), launch, ..hit })
}

/// Which reaction it is for a blow that finds the other's hips so `high`; `left`: whether it comes from the left of how
/// they stand, if from a side; `k`: its place in the attack's list
/// (0xB0050, 0xB3DB0).
fn sided(id: u16, k: usize, left: Option<bool>, high: f32) -> u16 {
    let behind = k == react::AIR + 1;
    match id {
        // near the floor there is no room for the whole fall
        0x4180 | 0x4181 if k >= react::AIR && high <= 0.4 => 0x4182 + u16::from(behind),
        0x41a6 | 0x41a7 if k >= react::AIR && high <= 0.8 => 0x41a8 + u16::from(behind),
        ..react::PAIRS => id + u16::from(left == Some(matches!(k, 1 | 4 | 6 | 9))),
        _ => id,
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

/// One of a body's shapes: its place, from where to where it stands up, how thick it is.
type Shape = (Vec2, [f32; 2], f32);

/// Whether two bodies touch.
fn meet(a: &[Shape], b: &[Shape]) -> bool {
    a.iter().any(|&(p, [low, high], r)| {
        b.iter().any(|&(q, [from, to], s)| {
            let gap = (low - to).max(from - high).max(0.);
            p.distance_squared(q) + gap * gap < (r + s) * (r + s)
        })
    })
}

/// How deep two bodies are in each other, as they are seen, and the way from the first one out of it; `legs`: these too.
pub fn inside(a: &Bones, b: &Bones, legs: bool) -> (f32, Vec2) {
    const PARTS: [(usize, usize, f32); 6] =
        [(0, 1, 0.11), (2, 0, 0.12), (6, 7, 0.07), (7, 3, 0.05), (12, 13, 0.07), (13, 9, 0.05)];
    let parts = &PARTS[..if legs { 6 } else { 2 }];
    let mut most = (0., Vec2::ZERO);
    for (x, y) in parts.iter().flat_map(|x| parts.iter().map(move |y| (x, y))) {
        let (from, to) = (b[y.0].1, b[y.1].1);
        for k in 0..=6 {
            let at = a[x.0].1.lerp(a[x.1].1, k as f32 / 6.);
            let t = ((at - from).dot(to - from) / (to - from).length_squared().max(1e-6)).clamp(0., 1.);
            let off = from.lerp(to, t) - at;
            let deep = x.2 + y.2 - off.length();
            if deep > most.0 {
                most = (deep, off.xz());
            }
        }
    }
    most
}

/// What becomes of the ways of two who touch, `to`: from the first to the second. How far each is moved besides, and how
/// fast they are driven apart now.
fn shoved(both: [&Player; 2], at: [Vec2; 2], to: Vec2, more: f32) -> ([Vec2; 2], [f32; 2]) {
    let strikes = |p: &Player| matches!(p.doing, Attack | JumpAttack | Stomp);
    let into: [f32; 2] = [0, 1].map(|k| (at[k] - both[k].stood).dot([to, -to][k]).max(0.));
    // (a blow comes through, but not through a guard)
    let part = [0, 1].map(|k| if strikes(both[k]) && both[1 - k].doing != Blocked { 1. } else { SHOVE });
    // who gives way to whom
    let firm = both.map(|p| match p.doing {
        Jump | JumpAttack | Fall => 2,
        Attack | Stomp | Blocked => 1,
        Down => -1,
        _ => 0,
    });
    let out = both.map(|p| p.out + more);
    // what each gets from the other, away from them
    let push = [0, 1].map(|k| into[1 - k] * part[1 - k] + out[k]);
    let by = [0, 1].map(|k| {
        let mut back = into[k] * (1. - part[k]);
        if firm[k] <= firm[1 - k] {
            back += push[k];
        }
        if firm[k] < firm[1 - k] {
            back += push[1 - k];
        }
        [-to, to][k] * back
    });
    (by, out)
}

/// The spheres of the limbs of list `parts`: where and how thick.
fn limbs(f: &Fighter, bones: &Bones, parts: usize) -> Vec<(Vec3, f32)> {
    let list = f.parts.get(parts).filter(|p| !p.is_empty()).or_else(|| f.parts.get(1));
    let sphere = |&(bone, sphere): &(usize, usize)| {
        let (turn, at) = bones.get(bone)?;
        let [x, y, z, r] = f.spheres.get(sphere)?.map(|v| v as f32);
        Some((*at + *turn * Vec3::new(x, y, z), r))
    };
    list.into_iter().flatten().filter_map(sphere).collect()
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
    limbs(f, &mine, parts).into_iter().find_map(|(at, r)| {
        BODY.iter().find_map(|&(p, q, thick)| {
            let (p, q) = (theirs[p].1, theirs[q].1);
            let along = (q - p).length_squared();
            let t = if along > 0. { ((at - p).dot(q - p) / along).clamp(0., 1.) } else { 0. };
            let near = p.lerp(q, t);
            (near.distance(at) < r + thick).then(|| at.lerp(near, 0.5))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a move, and after the next of a string, one stands with the foot ahead that is there when it ends.
    #[test]
    fn the_foot_ahead_stays() -> anyhow::Result<()> {
        let Some(app) = crate::tests::open()? else { return Ok(()) };
        let all = &app.data.fighters;
        // moves where it makes a difference, and those the scripts are right about; then the same of strings
        let mut count = [[0; 2]; 2];
        for (i, f) in all.iter().enumerate() {
            let mut ends = |mut p: Player, string: bool| {
                p.frame = f.length(p.motion) - 1;
                let end = p.bones(all);
                let look = (end[2].0 * Vec3::Z).xz().dot(p.face);
                if end[2].1.y < LOW + 0.1 || look.abs() < 0.3 {
                    return;
                }
                // how far the feet are from there in the stance, on either side
                let far = [false, true].map(|side| {
                    let mut q = p.clone();
                    q.act(all, Free, common::STANCE);
                    q.sides(side);
                    q.face *= look.signum();
                    let b = q.bones(all);
                    [3, 9].map(|k| b[k].1.distance(end[k].1)).iter().sum::<f32>()
                });
                if (far[0] - far[1]).abs() > 0.2 {
                    let n = &mut count[usize::from(string)];
                    n[0] += 1;
                    n[1] += u32::from((far[1] < far[0]) == p.foot(all));
                }
            };
            let strikes = |n: u16| state::strikes(f.action(n).2) && f.can(n);
            for n in (0..f.actions.len() as u16).filter(|&n| strikes(n)) {
                let mut p = Player::new(0, 0, i, Vec2::ZERO);
                p.act(all, Attack, n);
                if f.script(p.motion).is_some_and(|s| s.of(op::STAYS[0]).next().is_some()) {
                    continue;
                }
                p.frame = f.opens(n);
                let sets = (26..33).filter_map(|s| f.sets.get(s)).flatten();
                for next in sets.filter(|c| commands::plain(c, n)).filter_map(|c| commands::action(c)) {
                    if next != n && strikes(next) {
                        let mut q = p.clone();
                        q.start(all, next);
                        ends(q, true);
                    }
                }
                ends(p, false);
            }
        }
        println!("{count:?}");
        assert!(count.iter().all(|n| n[0] > 300 && n[1] * 10 > n[0] * 9), "{count:?}");
        Ok(())
    }

    /// A throw with the other foot ahead is the mirror image of the same throw.
    #[test]
    fn throws_with_either_foot() -> anyhow::Result<()> {
        let Some(app) = crate::tests::open()? else { return Ok(()) };
        let all = &app.data.fighters;
        let mut count = 0;
        for (i, f) in all.iter().enumerate() {
            for n in (0..f.actions.len() as u16).filter(|&n| f.action(n).2 == state::THROW) {
                let far = [false, true].map(|other| {
                    let mut g = Fight::new(Mode::Watch, &[i, (i + 1) % all.len()], Rules::default());
                    g.players[0].sides(other);
                    g.throw(all, 0, 1, n).then(|| {
                        (0..40).for_each(|_| g.players.iter_mut().for_each(|p| p.advance(all, p.face, false, 1.)));
                        let [a, b] = [0, 1].map(|k| g.players[k].bones(all));
                        [0, 1, 2].map(|k| a[k].1.distance(b[k].1))
                    })
                });
                if let [Some(a), Some(b)] = far {
                    count += 1;
                    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01), "{} {n} {far:?}", f.name);
                }
            }
        }
        println!("{count} throws");
        assert!(count > 200);
        Ok(())
    }

    /// A step to the side goes the same way whichever foot is ahead.
    #[test]
    fn steps_to_the_side() -> anyhow::Result<()> {
        let Some(app) = crate::tests::open()? else { return Ok(()) };
        let all = &app.data.fighters;
        for i in 0..all.len() {
            for (pad, right) in [(button::UP, true), (button::DOWN, true), (button::UP, false), (button::DOWN, false)] {
                let way = [false, true].map(|other| {
                    let face = if right { Vec2::X } else { -Vec2::X };
                    let mut p = Player::new(0, 0, i, Vec2::ZERO);
                    (p.face, p.right) = (face, right);
                    p.act(all, Free, common::STANCE);
                    p.sides(other);
                    for t in 0..25 {
                        p.read(if (8..11).contains(&t) { pad } else { 0 }, right);
                        p.advance(all, face, false, 3.);
                    }
                    p.pos.y
                });
                assert!(way[0].abs() > 0.1 && way[0] * way[1] > 0., "{} {right} {way:?}", all[i].name);
                assert_eq!(way[0] > 0., pad == button::DOWN, "{} {right} {way:?}", all[i].name);
            }
        }
        Ok(())
    }

    #[test]
    fn bodies_push_each_other() {
        let at = |x: f32| (Vec2::new(x, 0.), [0., 1.8], 0.26);
        assert!(meet(&[at(0.)], &[at(0.5)]) && !meet(&[at(0.)], &[at(0.53)]));
        // over a head there is nobody
        assert!(!meet(&[at(0.)], &[(Vec2::ZERO, [2.4, 3.], 0.26)]));

        let mut both = [0., 0.5].map(|x| {
            let mut p = Player::new(0, 0, 0, Vec2::new(x, 0.));
            p.stood = p.pos;
            p
        });
        let ways = |both: &[Player; 2], step: f32| {
            let at = [Vec2::new(step, 0.), both[1].pos];
            shoved([&both[0], &both[1]], at, Vec2::X, 0.).0.map(|v| v.x)
        };
        // walking, both go on together, slower
        (both[0].doing, both[1].doing) = (Free, Free);
        let [a, b] = ways(&both, 0.1);
        assert!((0.1 + a - 0.1 * SHOVE).abs() < 1e-6 && (b - 0.1 * SHOVE).abs() < 1e-6);
        // a blow drives the other back
        both[0].doing = Attack;
        let [a, b] = ways(&both, 0.1);
        assert!(a.abs() < 1e-6 && (b - 0.1).abs() < 1e-6);
        // where they go apart nobody is held
        both[0].doing = Free;
        assert_eq!(ways(&both, -0.1), [0., 0.]);
    }

    #[test]
    fn the_side_and_the_height_choose_the_reaction() {
        assert_eq!(
            [None, Some(true), Some(false)].map(|left| sided(0x4168, react::STAND, left, 1.)),
            [0x4168, 0x4168, 0x4169]
        );
        assert_eq!(
            [None, Some(true), Some(false)].map(|left| sided(0x4168, react::STAND + 1, left, 1.)),
            [0x4168, 0x4169, 0x4168]
        );
        assert_eq!([1.5, 0.3].map(|high| sided(0x4180, react::AIR, Some(false), high)), [0x4180, 0x4182]);
        assert_eq!([1.5, 0.7].map(|high| sided(0x41a7, react::AIR + 1, None, high)), [0x41a7, 0x41a9]);
        assert_eq!(sided(NONE, react::GUARD, Some(false), 1.), NONE);
    }
}
