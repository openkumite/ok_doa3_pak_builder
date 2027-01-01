//! The fight data of the pack (the converter's `fight.rs` tells the files' own form) and the motions.
use anyhow::{Context, Result};
use glam::{Quat, Vec2, Vec3};
use kumite_sdk as sdk;
use ok_doa3_converter::{
    character::{self, NBONES, V3},
    motion,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

/// What an action is, by its state in the disc's list.
pub mod state {
    pub const THROW: u8 = 4;
    pub const HOLD: u8 = 5;
    pub const HELD: u8 = 6;
    pub const GUARD: u8 = 7;
    pub const STUN: u8 = 8;
    pub const FALL: u8 = 9;
    pub const STOMP: u8 = 14;
    pub const GRAB: u8 = 16;
    pub fn strikes(s: u8) -> bool {
        s == 2 || s == 3
    }
}
/// No action, or a reaction that is none.
pub const NONE: u16 = 0xffff;
/// An attack's reactions: standing (then +1: from behind), guarded, counter hit; crouching the same; in the air.
pub mod react {
    pub const STAND: usize = 0;
    pub const GUARD: usize = 2;
    pub const COUNTER: usize = 3;
    pub const CROUCH: usize = 5;
    pub const AIR: usize = 10;
    /// From here on a reaction is the attacker's own, and so is its motion.
    pub const THEIRS: u16 = 0x42ab;
    /// Below this they come in pairs, one for each side of the blow.
    pub const PAIRS: u16 = 0x4176;
}

/// Motion, what follows it, state, attack.
#[derive(Clone, Copy, Deserialize)]
pub struct Action(pub u16, pub u8, pub u8, pub u8);
/// Motion, state, ticks (255: as long as the motion), launch (255: none), whether the side of the blow mirrors it.
#[derive(Clone, Copy, Deserialize)]
pub struct Reaction(pub u16, pub u8, pub u8, pub u8, #[serde(default)] pub bool);
#[derive(Deserialize)]
pub struct Attack {
    pub reactions: Vec<u16>,
    /// Which kind of hold catches it; below 0 none.
    pub hold: i16,
    /// 1 high, 2 middle, 3 low.
    pub level: u8,
    /// The side it comes from: 1 or 2; 0 neither.
    #[serde(default)]
    pub side: u8,
    pub damage: u16,
    /// The action that follows by itself when it hits.
    pub next: u16,
    /// How many ticks before the attacker the other is free: after a guard, after a hit.
    pub less: [i16; 2],
    /// Which list of turns its launch gets.
    pub turns: u8,
}
#[derive(Deserialize)]
pub struct Pair {
    pub apart: f32,
    pub damage: Vec<u16>,
    /// It can end at a wall: how near one must be, and where (an angle, 0x10000 a turn: ahead of who throws).
    #[serde(default)]
    pub wall: Option<(f32, i32)>,
}
/// A throw that becomes another at a wall: the action, what it becomes, how near the wall must be (0: `Pair::wall` says
/// it), how far from it the victim is put (0: they stay), whether a wall that gives way will do, whether both turn
/// square to it.
#[derive(Deserialize)]
pub struct Walled(pub u16, pub u16, pub f32, pub f32, pub bool, pub bool);
#[derive(Deserialize)]
pub struct Stomp {
    pub damage: Vec<u16>,
    pub victim: [u16; 2],
}
/// Of a motion: its hits (first frame, frame after the last, list of parts), its sounds (frame, which) and what else
/// happens (frame, one of `op`, number).
#[derive(Default, Deserialize)]
pub struct Script(pub Vec<[u16; 3]>, pub Vec<[u16; 2]>, pub Vec<[u16; 3]>);
/// The converter's `KEPT` ops.
pub mod op {
    /// From here the motion goes on from another frame of it (1: the first), again and again.
    pub const AGAIN: u16 = 0;
    /// The next motion has the other foot ahead: left and right change places in it.
    pub const FOOT: u16 = 0xa;
    /// They do in this one.
    pub const TURN: u16 = 0x33;
    /// Where it starts: it has left and right as the last one had; with the second that is how they stand from then on.
    pub const STAYS: [u16; 2] = [0x1e, 0x69];
    /// A string can go on from here (two kinds), until ..
    pub const OPEN: [u16; 2] = [9, 0x39];
    pub const SHUT: u16 = 0x3a;
    /// A part of a throw's damage, in the victim's script.
    pub const HURT: u16 = 0xe;
    pub const SHAKE: u16 = 0x13;
    /// One of `Fighter::mood`'s.
    pub const FACE: u16 = 0x14;
    pub const STILL: u16 = 0x15;
    /// A hold catches it from here until ..
    pub const CATCH: [u16; 2] = [0x1a, 0x1b];
    /// Stunned without a way out.
    pub const LOST: u16 = 0x20;
    /// How the next hit and counter hit sound; and in the victim's script: now.
    pub const SOUND: [u16; 2] = [0x22, 0x2d];
    pub const STRUCK: u16 = 0x23;
    /// One of `Fighter::cries`: of the first 3, of the last 3.
    pub const CRY: [u16; 2] = [0x3f, 0x58];
    /// A step on the floor, a body.
    pub const FLOOR: [u16; 2] = [0x51, 0x52];
}
/// What a move plays where that is not just the motion of its number: from which frame on, which motion, and what is
/// added to the frame.
type Heads = HashMap<u16, Vec<(u16, u16, i32)>>;
impl Script {
    /// The frames where `op` is, with its number.
    pub fn of(&self, op: u16) -> impl Iterator<Item = (u16, u16)> + '_ {
        self.2.iter().filter(move |o| o[1] == op).map(|o| (o[0], o[2]))
    }
    /// Whether `op` was there an odd number of times up to `frame`.
    fn odd(&self, op: u16, frame: u16) -> bool {
        self.of(op).filter(|o| o.0 <= frame).count() % 2 == 1
    }
}

/// What a face does, for the brows and lids and for the mouth: which shape, in how many ticks, how much of it then. The
/// one that takes no time ends it.
pub type Keys = [Vec<(u16, u16, f32)>; 2];

#[derive(Deserialize)]
pub struct Common {
    motions: String,
    /// At rest, hit, .., and the last a blink.
    #[serde(default)]
    faces: Vec<Keys>,
    reactions: Vec<Reaction>,
    moves: HashMap<u16, Script>,
    #[serde(default)]
    heads: Heads,
    /// Angle (0x10000 a turn), metres a tick, which gravity.
    pub launches: Vec<(i32, f32, usize)>,
    /// What a tick takes from the speed up while rising and while falling, what it leaves of the speed ahead, and what
    /// it takes from that.
    pub gravities: Vec<[f32; 4]>,
    #[serde(skip)]
    own: OnceLock<Motions>,
}

#[derive(Deserialize)]
pub struct Fighter {
    /// The disc's short name.
    pub id: String,
    pub name: String,
    /// Nationality, sex, birthday, blood type, height and weight, sizes, style, occupation, food, hobby.
    pub profile: Vec<String>,
    /// How far they are thrown.
    pub weight: f32,
    pub song: u8,
    /// Clips of their voice (the high byte: whose).
    pub cries: Vec<u16>,
    pub voice: String,
    motions: String,
    #[serde(default)]
    faces: Vec<Keys>,
    pub skeleton: [V3; NBONES],
    pub costumes: Vec<String>,
    pub actions: Vec<Action>,
    pub sets: Vec<Vec<Vec<u8>>>,
    pub attacks: Vec<Attack>,
    pub throws: Vec<Pair>,
    pub holds: Vec<Pair>,
    #[serde(default)]
    pub walled: Vec<Walled>,
    #[serde(default)]
    pub paired: Vec<Paired>,
    /// As the partner of somebody they have no throw of their own with: how much further off they start, the throw they
    /// do then, and the entry of `throws` with its damage.
    #[serde(default)]
    pub aid: Option<(f32, u16, usize)>,
    pub stomps: Vec<Stomp>,
    #[serde(default)]
    pub intros: Vec<Show>,
    #[serde(default)]
    pub wins: Vec<Show>,
    pub held: Vec<Vec<u16>>,
    pub grabs: Vec<Vec<u16>>,
    reactions: Vec<Reaction>,
    /// How the head may turn (the converter's `fight::head`).
    pub head: ([i16; 8], f32, [[i16; 2]; 9]),
    /// Bones that hit, each with one of the spheres.
    pub parts: Vec<Vec<(usize, usize)>>,
    pub spheres: Vec<[f64; 4]>,
    frames: Vec<[u16; 6]>,
    moves: HashMap<u16, Script>,
    #[serde(default)]
    heads: Heads,
    #[serde(skip)]
    pub common: Arc<Common>,
    #[serde(skip)]
    own: OnceLock<Motions>,
}
impl Default for Common {
    fn default() -> Self {
        Self {
            faces: vec![],
            motions: String::new(),
            reactions: vec![],
            moves: HashMap::new(),
            heads: HashMap::new(),
            launches: vec![],
            gravities: vec![],
            own: OnceLock::new(),
        }
    }
}

/// A throw of a tag battle, with the partner's help.
#[derive(Deserialize)]
pub struct Paired {
    /// The throw it stands for.
    pub from: u16,
    /// The partner's id; none: anybody.
    pub with: Option<String>,
    pub act: u16,
    /// The partner's action, among the same fighter's; none: what their `aid` says.
    pub mate: Option<u16>,
    /// How far behind the one thrown the partner comes from.
    pub apart: f32,
    /// The motions of the three, for numbers the fighter's own file has nothing for.
    motions: Option<String>,
    /// The partner goes on with this throw of theirs.
    pub then: Option<u16>,
    #[serde(skip)]
    own: OnceLock<Motions>,
}
/// A motion of `Fighter::paired`: its entry in the bits from 10 on.
const PAIR: u16 = 0x8000;

/// One of the camera's looks at somebody: [down, round them from before them (65536 a turn), degrees of picture, metres
/// away, aside, up, ahead].
pub type Look = [f32; 7];
/// What a fighter does and says before a fight or when they have won.
#[derive(Deserialize)]
pub struct Show {
    pub act: u16,
    /// Only to this one.
    pub foe: Option<String>,
    pub text: Option<String>,
    /// The camera: from one look to the other in so many ticks, one after the other.
    pub shots: Vec<(Look, Look, u32)>,
}

/// A `.mot` file; its motions are read as they are asked for.
struct Motions {
    bytes: Vec<u8>,
    table: Vec<(u32, usize)>,
    /// Where empty slots point to.
    none: Option<usize>,
    read: Mutex<HashMap<u16, Option<Arc<motion::Motion>>>>,
}
impl Motions {
    /// `pair`: of a throw with the partner.
    fn new(bytes: Vec<u8>, pair: bool) -> Self {
        let table = motion::table(&bytes, pair);
        let none = table.first().map(|t| t.1).filter(|_| !pair);
        Self { table, none, bytes, read: Default::default() }
    }
    fn open(file: &str, pair: bool) -> Self {
        Self::new(sdk::file(&format!("assets/{file}")).unwrap_or_default(), pair)
    }
    fn get(&self, n: u16) -> Option<Arc<motion::Motion>> {
        let read = || {
            let at = self.table.iter().find(|t| t.0 == u32::from(n))?.1;
            // (an empty slot points at the first motion)
            if n != 0 && Some(at) == self.none {
                return None;
            }
            motion::Motion::parse(&self.bytes, at).ok().map(Arc::new)
        };
        self.read.lock().unwrap_or_else(PoisonError::into_inner).entry(n).or_insert_with(read).clone()
    }
}

/// A bone's turn and place.
pub type Bones = [(Quat, Vec3); NBONES];

/// From a fighter's own axes (x to the left, z ahead) to the ground's.
pub fn ground(face: Vec2, x: f32, z: f32) -> Vec2 {
    face * z + Vec2::new(face.y, -face.x) * x
}

impl Fighter {
    /// The high byte of the clips of their voice.
    pub fn voice_slot(&self) -> Option<u16> {
        self.cries.first().map(|c| c >> 8)
    }
    /// Reads the motions with `read`, where the engine does not have this pack for its own.
    pub fn open(&self, read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<()> {
        for (own, file) in [(&self.own, &self.motions), (&self.common.own, &self.common.motions)] {
            if own.get().is_none() {
                let _ = own.set(Motions::new(read(file)?, false));
            }
        }
        for p in &self.paired {
            if let (Some(file), None) = (&p.motions, p.own.get()) {
                let _ = p.own.set(Motions::new(read(file)?, true));
            }
        }
        Ok(())
    }
    /// What the face does for number `n` of a script: everybody's, then their own.
    pub fn mood(&self, n: usize) -> Option<&Keys> {
        self.common.faces.iter().chain(&self.faces).nth(n)
    }
    fn file(&self, n: u16) -> &Motions {
        if n & PAIR != 0
            && let Some(p) = self.paired.get(usize::from((n & !PAIR) >> 10))
            && let Some(file) = &p.motions
        {
            p.own.get_or_init(|| Motions::open(file, true))
        } else if n < 0x2000 {
            self.own.get_or_init(|| Motions::open(&self.motions, false))
        } else {
            self.common.own.get_or_init(|| Motions::open(&self.common.motions, false))
        }
    }
    pub fn action(&self, n: u16) -> Action {
        let mut a = self.actions.get(usize::from(n)).copied().unwrap_or(Action(0, 0, 255, 255));
        // (some holds of one height only have an empty motion: they look like the general one, with the same times)
        if a.2 == state::HOLD && !self.has(a.0) {
            let general = match n {
                0x72..=0x75 => 0x70,
                0x76..=0x77 => 0x71,
                _ => n,
            };
            a.0 = self.actions[usize::from(general)].0;
        }
        a
    }
    /// Of action `n`: its frame before the hit, then how many more of the hit, after it, ..
    pub fn frames(&self, n: u16) -> [u16; 6] {
        let mut all = self.frames.get(usize::from(n)).copied().unwrap_or_default();
        all[0] = all[0].saturating_add(self.begin(self.action(n).0));
        all
    }
    fn head(&self, move_: u16) -> &[(u16, u16, i32)] {
        let own = move_ < 0x2000 || move_ & PAIR != 0;
        let heads = if own { &self.heads } else { &self.common.heads };
        heads.get(&(move_ & 0x3ff)).map_or(&[], Vec::as_slice)
    }
    /// The frame move `n` starts with: some are the end of a longer motion.
    pub fn begin(&self, n: u16) -> u16 {
        self.head(n).first().map_or(0, |p| p.0.saturating_sub(1))
    }
    /// The motion and the frame of it that move `n` shows in `frame`.
    fn shows(&self, n: u16, frame: u16) -> (u16, u16) {
        let head = self.head(n);
        let Some(&(_, motion, more)) = head.iter().rfind(|p| p.0 <= frame).or(head.first()) else { return (n, frame) };
        let at = (i32::from(frame.max(self.begin(n))) + more).max(0) as u16;
        // (with the partner's help it is one of that file)
        let pair = if n & PAIR != 0 && motion < 0x400 { n & !0x3ff | motion } else { motion };
        let there = |m: u16| self.file(m).get(m & 0x3ff).is_some();
        if pair != motion && !there(pair) { (n, frame) } else { (pair, at) }
    }
    fn shown(&self, n: u16, frame: u16) -> (&Motions, Option<Arc<motion::Motion>>, u16) {
        let (motion, at) = self.shows(n, frame);
        let file = self.file(motion);
        (file, file.get(motion & 0x3ff), at)
    }
    /// From which frame a string goes on after action `n`.
    pub fn opens(&self, n: u16) -> u16 {
        let script = self.script(self.action(n).0);
        let at = script.and_then(|s| s.2.iter().find(|o| op::OPEN.contains(&o[1])));
        let [start, active, _, more, ..] = self.frames(n);
        let more = more.saturating_sub(self.begin(self.action(n).0));
        at.map_or(start + active + more, |o| o[0])
    }
    /// The frames of throw `n` its next part may begin in: there the two are as that one starts.
    pub fn goes_on(&self, n: u16) -> std::ops::Range<u16> {
        let [start, open, ..] = self.frames(n);
        // (some motions stop just before)
        let start = start.min(self.length(self.action(n).0).saturating_sub(1));
        start..start + open.max(1)
    }
    pub fn attack(&self, n: u16) -> Option<&Attack> {
        self.attacks.get(usize::from(self.action(n).3))
    }
    pub fn script(&self, motion: u16) -> Option<&Script> {
        // (those of a throw with the partner have theirs in the fighter's own list)
        let own = motion < 0x2000 || motion & PAIR != 0;
        if own { self.moves.get(&(motion & 0x3ff)) } else { self.common.moves.get(&(motion & 0x3ff)) }
    }
    /// Whether left and right have changed places by `frame` of a motion, by what its script says with `op`.
    pub fn changed(&self, motion: u16, op: u16, frame: u16) -> bool {
        self.script(motion).is_some_and(|s| s.odd(op, frame))
    }
    /// Where a motion that is played again and again turns back, and the frame it goes on with.
    pub fn again(&self, motion: u16) -> (u16, u16) {
        let said = self.script(motion).and_then(|s| s.of(op::AGAIN).next());
        said.map_or((self.length(motion), self.begin(motion)), |(from, to)| (from.max(1), to.saturating_sub(1)))
    }
    pub fn has(&self, motion: u16) -> bool {
        self.shown(motion, 0).1.is_some()
    }
    /// The motion of action `n` in throw `pair` with the partner.
    pub fn motion(&self, n: u16, pair: Option<usize>) -> u16 {
        let own = self.action(n).0;
        let with = |&k: &usize| own < 0x400 && self.paired.get(k).is_some_and(|p| p.motions.is_some());
        let there = pair.filter(with).map(|k| PAIR | (k as u16) << 10 | own);
        there.filter(|&m| self.has(m)).unwrap_or(own)
    }
    /// The partner's motion that comes after `victim` in the same file: the disc names an empty one for some.
    pub fn next_motion(&self, victim: u16) -> Option<u16> {
        let after = |t: &&(u32, usize)| victim & PAIR != 0 && t.0 > u32::from(victim & 0x3ff);
        self.file(victim).table.iter().filter(after).map(|t| t.0 as u16 | victim & !0x3ff).min()
    }
    /// Some commands are left whose motion the disc does not have.
    pub fn can(&self, action: u16) -> bool {
        self.has(self.action(action).0)
    }
    /// Until which frame move `motion` lasts.
    pub fn length(&self, motion: u16) -> u16 {
        let more = self.head(motion).last().map_or(0, |p| p.2);
        self.shown(motion, u16::MAX).1.map_or(1, |m| (m.frames as i32 - more).clamp(1, 60_000) as u16)
    }
    pub(crate) fn sample(&self, motion: u16, frame: u16) -> [f64; motion::NUM_TRACKS] {
        let (file, m, frame) = self.shown(motion, frame);
        let Some(m) = m else { return [0.; motion::NUM_TRACKS] };
        m.sample(&file.bytes, usize::from(frame).min(m.frames.saturating_sub(1)))
    }
    /// Where the hips are in the motion's own space.
    pub fn root(&self, motion: u16, frame: u16) -> Vec3 {
        let s = self.sample(motion, frame);
        Vec3::new(s[0] as f32, s[1] as f32, s[2] as f32)
    }
    /// The bones of a fighter of these sizes whose hips are above `pos`.
    pub fn bones(&self, sizes: &[V3; NBONES], motion: u16, frame: u16, pos: Vec2, height: f32, face: Vec2) -> Bones {
        let s = self.sample(motion, frame);
        let pose = character::pose(sizes, &s);
        let turn = Quat::from_rotation_y(face.x.atan2(face.y));
        let at = |o: V3| Vec3::new((o[0] - s[0]) as f32, o[1] as f32, (o[2] - s[2]) as f32);
        pose.world.map(|f| {
            let f = f.unwrap_or(character::I3);
            let q = f.quat().map(|v| v as f32);
            let place = turn * at(f.o) + Vec3::new(pos.x, height, pos.y);
            (turn * Quat::from_array(q).normalize(), place)
        })
    }
    /// A reaction of an attack of anybody's, on this fighter.
    pub fn reaction(&self, id: u16) -> Option<Reaction> {
        let i = usize::from(id & 0x3fff);
        match i {
            _ if id >= 0xfff0 => None,
            0..0x1e => self.reactions.get(i).copied(),
            0x1e..0x2ab => self.common.reactions.get(i - 0x1e).copied(),
            _ => self.reactions.get(i - 0x28d).copied(),
        }
    }
    /// The plain throw's reach: the one that leads to the first row of throws.
    pub fn grab(&self) -> Option<u16> {
        self.actions.iter().position(|a| a.2 == state::GRAB && a.3 == 0).map(|n| n as u16)
    }
    /// Their motions for when they have won, whoever it was.
    pub fn poses(&self) -> Vec<u16> {
        self.wins.iter().filter(|s| s.foe.is_none()).map(|s| self.action(s.act).0).collect()
    }
    /// The attacks that go on after attack `n`.
    pub fn strings(&self, n: u16) -> Vec<u16> {
        let sets = (26..33).filter_map(|s| self.sets.get(s)).flatten().filter(|c| crate::commands::plain(c, n));
        sets.filter_map(|c| crate::commands::action(c)).filter(|&n| self.can(n)).collect()
    }
    /// How many attacks can go on after attack `n`, one after the other; it looks no farther than `most`.
    pub fn depth(&self, n: u16, most: usize) -> usize {
        let Some(most) = most.checked_sub(1) else { return 0 };
        self.strings(n).into_iter().map(|n| 1 + self.depth(n, most)).max().unwrap_or(0)
    }
    /// The first action of state `s` that command set `set` can start.
    pub fn first(&self, set: usize, s: u8) -> Option<u16> {
        let acts = self.sets.get(set)?.iter().filter_map(|c| crate::commands::action(c));
        acts.into_iter().find(|&a| self.action(a).2 == s)
    }
}

/// Reads the manifest's list; every fighter gets the common data.
pub fn link(all: &mut [Fighter], common: Common) -> Result<()> {
    let common = Arc::new(common);
    for f in all {
        f.common = common.clone();
        f.costumes.first().with_context(|| format!("{} has no costume", f.name))?;
    }
    Ok(())
}
