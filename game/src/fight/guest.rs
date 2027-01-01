//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which the second player of the fight stands for: built as the guest is, and doing a like thing.
use super::*;
use crate::ground::Post;
use anyhow::{Context, Result, ensure};
use glam::Mat4;
use ok_doa3_converter::character::{I3, NBONES, PARENT, bind_skeleton};
use ok_pak_common::{
    input::Pad,
    rig::{Joint, Rig},
    versus::{self, Attack, Contact, Grab, Impulse, Level, Sweep, View},
};
use std::path::Path;

/// The fighter in the list the fight is given: there is no other.
const ME: usize = 0;
/// Of the bones.
const HEAD: usize = 1;
const HIPS: usize = 2;
const FEET: [usize; 2] = [3, 9];
/// (`Joint`'s left is at -X of one who looks to +Z: this game's right)
const JOINTS: [(Joint, usize); 15] = [
    (Joint::Hips, HIPS),
    (Joint::Chest, 0),
    (Joint::Head, HEAD),
    (Joint::ArmL, 14),
    (Joint::ElbowL, 10),
    (Joint::HandL, 11),
    (Joint::ArmR, 8),
    (Joint::ElbowR, 4),
    (Joint::HandR, 5),
    (Joint::ThighL, 12),
    (Joint::KneeL, 13),
    (Joint::FootL, 9),
    (Joint::ThighR, 6),
    (Joint::KneeR, 7),
    (Joint::FootR, 3),
];
/// The effects and the voices, as loud as the disc has them.
const LOUD: [f32; 2] = [crate::VOLUMES[1], crate::VOLUMES[2]];
/// A foreign fighter has no holds to get out of a stun with: no stun is longer, in ticks.
const LONGEST: u32 = 45;
/// For how many ticks after an attack the other is open to a blow, as the computer sees it.
const ENDS: u32 = 12;

/// A file of the pack to hear, and how loud.
pub type Call = (String, f32);

struct Data {
    all: [Fighter; 1],
    rig: Rig,
    /// Their own attacks, by level: one with the hand and one with the foot, which stand for any the other does.
    blows: [[u16; 2]; 3],
    /// Attacks that are taken as a light one, a heavy one and one that throws off the feet are, by level.
    taken: [[usize; 3]; 3],
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    fight: Fight,
    health: i32,
    /// How many ticks the other is stunned yet by a hit of the guest's, or how long ago it sent them through the air.
    stunned: u32,
    sent: Option<u32>,
    /// How many ticks ago the other's attack was over, if that is not long ago.
    ended: u32,
    /// How many ticks their entrance goes on.
    entered: Option<u32>,
    /// The one in the hands had so much health when it began; and nobody else knows of it yet.
    pair: Option<i32>,
    caught: bool,
    /// The pad of the thrower.
    pad: u16,
    /// The bones a tick ago, in which action.
    last: Option<(u16, Bones)>,
    /// What a blow of another game carries them farther than their own motion does, a tick, and for how long.
    push: (Vec2, u32),
    calls: Vec<Call>,
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
fn on(v: Vec2, y: f32) -> Vec3 {
    Vec3::new(v.x, y, v.y)
}
/// Life in this game's points of what is left of 10000.
fn points(health: i32) -> u16 {
    if health > 0 { (health * i32::from(LIFE) / 10000).max(1) as u16 } else { 0 }
}
/// The other way round.
fn share(damage: u16) -> i32 {
    i32::from(damage) * 10000 / i32::from(LIFE)
}
/// The pad as the engine has it.
fn pressed(pad: Pad) -> u16 {
    let ways = [(pad.up, button::UP), (pad.right, button::RIGHT), (pad.down, button::DOWN), (pad.left, button::LEFT)];
    ways.into_iter().fold(u16::from(pad.buttons & 15), |all, (on, bit)| if on { all | bit } else { all })
}
/// How far one flies who is launched so, and how high above the start.
fn flight(l: &Launch) -> (f32, f32) {
    let ([rising, falling, keeps, takes], mut rise, mut speed) = (l.pull, l.rise, l.drift.length());
    let (mut y, mut far, mut top) = (l.height, 0., l.height);
    for _ in 0..300 {
        (y, far) = (y + rise, far + speed);
        rise -= if rise < 0. { falling } else { rising };
        speed = (speed * keeps - takes).max(0.);
        top = f32::max(top, y);
        if y <= 0. && rise < 0. {
            break;
        }
    }
    (far, top)
}

fn rig(f: &Fighter, stance: &Bones) -> Result<Rig> {
    let bind = bind_skeleton(&f.skeleton).map(|b| Mat4::from_cols_array(&b.unwrap_or(I3).mat4_colmajor()));
    // (as high as the lower foot has it when they stand)
    let low = |y: [f32; 2]| y[0].min(y[1]);
    let up = low(FEET.map(|n| stance[n].1.y)) - low(FEET.map(|n| bind[n].w_axis.y));
    let bind = bind.map(|m| Mat4::from_translation(Vec3::Y * up) * m).to_vec();
    let mut kind = vec![None; NBONES];
    JOINTS.iter().for_each(|&(joint, n)| kind[n] = Some(joint));
    let rig = Rig::new(bind, PARENT.to_vec(), kind, 1., None);
    ensure!(rig.legs().is_some(), "no legs");
    Ok(rig)
}

/// A fall into another arena as this game has it, for a match with those of other games: who falls lies there in the end.
pub struct Plunge {
    pub rig: Rig,
    pub ticks: Vec<Instant>,
    /// In which of them they lie on the floor: after that only the other moves, and the camera.
    pub lands: usize,
    /// How the other runs to the edge up there, over it along +Z at height 0, and leaps after them: a tick each.
    pub run: Vec<Chaser>,
}
/// One who goes after another: the bones about `at`.
pub type Chaser = (Vec<Mat4>, Vec3);
/// How far from the edge a recorded run begins, and how deep the leap is followed.
const RUN_UP: f32 = 12.;
const PLUNGED: f32 = -6.;
/// A tick of it.
pub struct Instant {
    /// The bones about `at`.
    pub bones: Vec<Mat4>,
    pub at: Vec3,
    /// From where it is seen, to where, and how wide up and down.
    pub shot: (Vec3, Vec3, f32),
    /// What comes down with them, as in `Fight`.
    pub broken: u64,
    pub blows: Vec<(usize, u32)>,
    pub puffs: Vec<Puff>,
    pub calls: Vec<Call>,
    /// The other, once they have leapt down too.
    pub next: Option<Chaser>,
}
fn chaser(p: &Player, all: &[Fighter]) -> Chaser {
    let at = on(p.pos, p.floor + p.height);
    (p.seen(all).iter().map(|b| Mat4::from_rotation_translation(b.0, b.1 - at)).collect(), at)
}
impl Plunge {
    fn run(all: &[Fighter]) -> Vec<Chaser> {
        let mut fight = Fight::new(Mode::Versus, &[ME; 2], Rules::default());
        fight.edge = (Vec2::ZERO, Vec2::NEG_Y);
        let p = &mut fight.players[1];
        (p.pos, p.face, p.was) = (Vec2::NEG_Y * RUN_UP, Vec2::Y, None);
        p.stood = p.pos;
        let mut run = vec![];
        while run.len() < 600 && fight.players[1].height > PLUNGED {
            fight.leap(all, 1);
            run.push(chaser(&fight.players[1], all));
        }
        run
    }
    /// From `above` down to `below`, struck from `behind` or from the front. `f` is opened.
    pub fn new(f: Fighter, above: Arc<Ground>, below: Arc<Ground>, behind: bool) -> Result<Self> {
        let rig = rig(&f, &f.bones(&f.skeleton, f.action(common::STANCE).0, 0, Vec2::ZERO, 0., Vec2::Y))?;
        let all = [f];
        let mut fight = Fight::new(Mode::Versus, &[ME; 2], Rules::default());
        fight.edge = (above.start, if behind { -fight.players[0].face } else { fight.players[0].face });
        (fight.phase, fight.ground) = (Phase::Drop(0, 0), Some(above));
        fight.land(&all, below.clone(), 0);
        let (mut ticks, mut lands) = (vec![], None);
        while ticks.len() < 600 {
            let (p, other) = (&fight.players[0], &fight.players[1]);
            let (bones, at) = chaser(p, &all);
            let calls = fight.cues.iter().flat_map(|cue| match *cue {
                Cue::Common(id) if id != NONE => vec![(format!("fight_se_{id:03}"), LOUD[0])],
                Cue::Thing(k) => crash(&below.things[k]),
                // (who falls has a voice of their own)
                _ => vec![],
            });
            ticks.push(Instant {
                bones,
                at,
                shot: (fight.camera.eye, fight.camera.target, fight.camera.fov),
                broken: fight.broken,
                blows: fight.blows.clone(),
                puffs: fight.puffs.clone(),
                calls: calls.collect(),
                next: (other.height < AWAIT / 2.).then(|| chaser(other, &all)),
            });
            if p.doing == Down {
                lands = lands.or(Some(ticks.len() - 1));
            }
            if let (Some(lands), None, None) = (lands, fight.sunk, fight.fell) {
                return Ok(Self { rig, ticks, lands, run: Self::run(&all) });
            }
            fight.tick(&all, &Input::default());
        }
        anyhow::bail!("the fall into {} has no end", below.id)
    }
}
/// What is heard of a thing of an arena that is hit.
pub fn crash(t: &Post) -> Vec<Call> {
    let own = t.sounds.iter().filter_map(|s| Some((Path::new(&s.0).file_stem()?.to_str()?.to_string(), s.1 * LOUD[0])));
    // (the windows have a sound of their own)
    let common =
        (t.kind == 0 || t.kind == PANEL && t.sounds.is_empty()).then(|| (format!("fight_se_{CRASH:03}"), LOUD[0]));
    own.chain(common).collect()
}

impl Data {
    fn new(f: Fighter) -> Result<Self> {
        let stance = f.bones(&f.skeleton, f.action(common::STANCE).0, 0, Vec2::ZERO, 0., Vec2::Y);
        let rig = rig(&f, &stance)?;
        // what each attack does to one who stands before it
        let what = |n: usize| {
            let a = &f.attacks[n];
            let r = f.reaction(*a.reactions.first()?).filter(|r| f.has(r.0))?;
            let falls = r.3 != 255 || f.root(r.0, f.length(r.0) - 1).y < LOW;
            (a.damage > 0).then_some((usize::from(a.level.clamp(1, 3)) - 1, a.damage, falls))
        };
        let list: Vec<_> = (0..f.attacks.len()).filter_map(|n| Some((n, what(n)?))).collect();
        let pick = |level: usize, falls: bool, hard: bool| {
            let fit = list.iter().filter(|x| x.1.2 == falls);
            // (somebody has none that low: the nearest level has one)
            let key = |x: &&(usize, (usize, u16, bool))| {
                (x.1.0.abs_diff(level), if hard { u16::MAX - x.1.1 } else { x.1.1 }, x.0)
            };
            fit.min_by_key(key).map(|x| x.0).context("no such attack")
        };
        let row = |level| {
            Ok::<_, anyhow::Error>([pick(level, false, false)?, pick(level, false, true)?, pick(level, true, false)?])
        };
        let taken = [row(0)?, row(1)?, row(2)?];
        // (the kinds of holds are by level, and in each for hands and feet)
        let with = |hold: i16| {
            let is = |n: &u16| state::strikes(f.action(*n).2) && f.attack(*n).is_some_and(|a| a.hold == hold);
            (0..f.actions.len() as u16).find(is).with_context(|| format!("no attack of kind {hold}"))
        };
        let row = |k: i16| Ok::<_, anyhow::Error>([with(2 * k)?, with(2 * k + 1)?]);
        let blows = [row(0)?, row(1)?, row(2)?];
        Ok(Self { all: [f], rig, blows, taken })
    }
}

impl Guest {
    /// `read` gives a file of the pack.
    pub fn load(mut catalog: crate::Catalog, id: usize, read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Self> {
        ensure!(id < catalog.fighters.len(), "no such fighter");
        let fighter = catalog.fighters.swap_remove(id);
        fighter.open(read)?;
        let mut fight = Fight::new(Mode::Watch, &[ME; 2], Rules { skill: 2, ..Rules::default() });
        fight.phase = Phase::Play;
        fight.com = [false; 4];
        fight.seed += 40503 * id as u32;
        let mut guest = Self {
            data: Arc::new(Data::new(fighter)?),
            fight,
            health: 10000,
            stunned: 0,
            sent: None,
            ended: 0,
            entered: None,
            pair: None,
            caught: false,
            pad: 0,
            last: None,
            push: (Vec2::ZERO, 0),
            calls: vec![],
        };
        guest.reset(Vec3::ZERO, Vec3::X);
        Ok(guest)
    }

    fn me(&self) -> &Player {
        &self.fight.players[0]
    }
    fn fighter(&self) -> &Fighter {
        &self.data.all[ME]
    }
    pub fn puffs(&self) -> &[Puff] {
        &self.fight.puffs
    }
    /// The face, for `Model::express`.
    pub fn mood(&self) -> &Shapes {
        &self.me().mood.now
    }
    pub fn floor(&self) -> f32 {
        self.me().floor
    }
    pub fn rig(&self) -> Rig {
        self.data.rig.clone()
    }
    fn shown(&self, i: usize) -> Vec<Mat4> {
        let bones = self.fight.players[i].seen(&self.data.all);
        bones.iter().map(|b| Mat4::from_rotation_translation(b.0, b.1)).collect()
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.shown(0)
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.shown(1)
    }
    fn stands(&self, i: usize) -> Vec3 {
        let p = &self.fight.players[i];
        on(p.pos, p.floor + p.height)
    }
    pub fn position(&self) -> Vec3 {
        self.stands(0)
    }
    pub fn motion(&self) -> String {
        format!("doa3_{:x}", self.me().motion)
    }
    pub fn checksum(&self) -> u64 {
        let p = self.me();
        let place = [p.pos.x, p.pos.y, p.height, p.floor, p.face.x, p.face.y, p.rise].map(f32::to_bits);
        let own = [self.health as u32, p.motion.into(), p.frame.into(), p.struck, self.fight.seed, p.mirrored.into()];
        place
            .into_iter()
            .chain(own)
            .fold(0xcbf2_9ce4_8422_2325, |h, n| (h ^ u64::from(n)).wrapping_mul(0x100_0000_01b3))
    }
    pub fn set_cpu(&mut self, play: bool) {
        if play && !self.fight.com[0] {
            // two of them in one match do not think alike
            self.fight.seed ^= (self.me().pos.x * 1000.) as i32 as u32;
        }
        self.fight.com[0] = play;
    }
    /// They stand and may do as they please.
    pub fn free(&self) -> bool {
        self.health > 0 && self.me().doing == Free
    }
    pub fn shift(&mut self, d: Vec3) {
        let move_all = |bones: &mut Bones| bones.iter_mut().for_each(|b| b.1 += d);
        for p in &mut self.fight.players {
            (p.pos, p.stood, p.floor) = (p.pos + flat(d), p.stood + flat(d), p.floor + d.y);
            p.was.iter_mut().for_each(move_all);
        }
        self.last.iter_mut().for_each(|l| move_all(&mut l.1));
        self.fight.puffs.iter_mut().for_each(|p| p.at += d);
    }
    pub fn set_floor(&mut self, y: f32) {
        self.shift(Vec3::Y * (y - self.floor()));
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3) {
        let way = flat(forward).normalize_or(Vec2::X);
        for (i, along) in [0., 3.].into_iter().enumerate() {
            let mut p = Player::new(i, i, ME, flat(at) + way * along);
            (p.face, p.floor) = (if i == 0 { way } else { -way }, at.y);
            self.fight.players[i] = p;
        }
        self.fight.players[0].hp = points(self.health);
        self.fight.line = way;
        self.fight.puffs.clear();
        self.fight.cues.clear();
        self.fight.think = [0; 4];
        (self.stunned, self.sent, self.pair, self.caught) = (0, None, None, false);
        (self.last, self.push, self.entered) = (None, (Vec2::ZERO, 0), None);
        self.calls.clear();
    }
    /// How long it takes, in ticks.
    pub fn win(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        let data = self.data.clone();
        let f = self.fighter();
        let poses = f.poses();
        let pose = poses.get(self.fight.random(poses.len())).copied();
        let motion = pose.unwrap_or_else(|| self.fighter().action(common::STANCE).0);
        let long = self.fighter().length(motion);
        self.fight.players[0].play(&data.all, Win, motion);
        self.fight.players[0].action = common::STANCE;
        self.fight.players[0].was = None;
        u32::from(long) + 30
    }
    /// The same before the first round, with what they say; 0: they have no entrance.
    pub fn enter(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        let data = self.data.clone();
        if !self.fight.show(&data.all, 0, false) {
            return 0;
        }
        self.entered = Some(0);
        INTRO.into()
    }
    /// The camera of the entrance that goes on, of who stands on the left or on the right: from where, to where, and how
    /// wide up and down.
    pub fn shot(&self, seat: usize) -> Option<(Vec3, Vec3, f32)> {
        let (n, p, mut c) = (self.entered?, self.me(), Camera::default());
        c.show(on(p.pos, p.floor + CHEST), p.floor, p.face, &INTROS[seat % 2..=seat % 2], n, None);
        Some((c.eye, c.target, c.fov))
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        self.pose(at, other - at);
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    fn hear(&mut self) {
        let voice = &self.data.all[ME].voice;
        for cue in self.fight.cues.drain(..) {
            match cue {
                // (none: what strikes them is heard by its own game)
                Cue::Common(NONE) => {}
                Cue::Common(id) => self.calls.push((format!("fight_se_{id:03}"), LOUD[0])),
                Cue::Voice(0, id) => self.calls.push((format!("{voice}_{id:03}"), LOUD[1])),
                Cue::Speech(0, id) => self.calls.push((format!("line_{id:03}"), LOUD[1])),
                // (the other's voice is of their own game)
                Cue::Voice(..) | Cue::Speech(..) | Cue::Line(_) | Cue::Thing(_) => {}
            }
        }
    }

    /// The other one's place, and about what they do.
    fn mirror(&mut self, other: &View) {
        let data = self.data.clone();
        let f = &data.all[ME];
        let coming = other.windup.as_ref().map_or(0, |w| w.1);
        let busy = other.windup.as_ref().map(|w| &w.0).or(other.attack.as_ref());
        let floor = self.floor();
        self.stunned = self.stunned.saturating_sub(1);
        let stunned = self.stunned > 0;
        // (their own body takes a moment to leave the floor)
        self.sent = self.sent.map(|t| t + 1).filter(|&t| (other.air || t < 8) && !other.down);
        let sent = self.sent.is_some();
        let b = &mut self.fight.players[1];
        (b.pos, b.stood, b.floor) = (flat(other.position), flat(other.position), floor);
        b.height = (other.position.y - floor).max(0.);
        b.face = flat(other.forward).normalize_or(b.face);
        b.hp = points(other.health);
        (b.lent, b.was, b.gaze) = (None, None, None);
        if other.down || sent || !stunned {
            b.stun = None;
        }
        if !sent {
            b.juggled = 0;
        }
        let stands = usize::from(other.crouch);
        let (mut frame, mut ended) = (0, 0);
        (b.doing, b.action) = match () {
            _ if other.down => (Down, common::LIE.start),
            _ if sent => (Fall, NONE),
            _ if other.air => (Jump, common::JUMP[1]),
            _ if stunned => (Hit, NONE),
            _ if other.attacking => {
                let level = busy.map_or(1, |a| match a.level {
                    Level::High => 0,
                    Level::Mid => 1,
                    _ => 2,
                });
                let action = data.blows[level][usize::from(busy.is_some_and(|a| a.kick == Some(true)))];
                // (the hit is on from the frame after the start's last)
                let start = f.frames(action)[0];
                frame = if busy.is_none() { 0 } else { (start + 1).saturating_sub(coming as u16) };
                (Attack, action)
            }
            _ if other.guard => (Free, common::GUARD[stands]),
            // (its own game does not say how long it takes them to end an attack)
            _ if b.doing == Attack && b.frame > f.frames(b.action)[0] && self.ended < ENDS => {
                self.ended += 1;
                (frame, ended) = (f.length(f.action(b.action).0), self.ended);
                (Attack, b.action)
            }
            _ if other.crouch => (Free, common::CROUCH[0]),
            _ => (Free, common::STANCE),
        };
        b.lie = if other.down { b.lie.saturating_add(1) } else { 0 };
        b.motion = if b.action == NONE { f.action(common::STANCE).0 } else { f.action(b.action).0 };
        (b.frame, self.ended) = (frame, ended);
    }

    /// `pad`: of the thrower, for what a throw goes on with.
    pub fn steer(&mut self, pad: Pad, axis: Vec3) {
        self.pad = pressed(pad);
        self.fight.line = flat(axis).normalize_or(self.fight.line);
    }
    /// The pad for player 0, and their gaze and place a tick ago.
    fn feel(&mut self, pad: u16) -> (Vec2, f32) {
        let f = &mut self.fight;
        f.ticks = f.ticks.wrapping_add(1);
        f.puffs.retain_mut(|p| {
            p.age += 1;
            p.age < p.kind.life()
        });
        let between = f.players[1].pos - f.players[0].pos;
        let way = between.normalize_or(f.line);
        let p = &mut f.players[0];
        p.right = way.dot(f.line) > 0.;
        let right = p.right;
        p.read(pad, right);
        self.last = Some((p.motion, p.bones(&self.data.all)));
        (way, between.length())
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: versus::Phase) {
        self.calls.clear();
        self.fight.cues.clear();
        let data = self.data.clone();
        let all = &data.all[..];
        let fights = phase == versus::Phase::Fight && self.health > 0;
        if self.me().doing == Throw {
            // (nobody came into the hands)
            let face = self.me().face;
            self.fight.players[0].settle(all, face);
        }
        (self.pair, self.caught) = (None, false);
        self.mirror(other);
        self.steer(pad, axis);
        self.fight.phase = Phase::Play;
        self.entered = self.entered.map(|n| n + 1);
        let held = match fights {
            true if self.fight.com[0] => self.fight.ai(all, 0),
            true => self.pad,
            _ => 0,
        };
        let (way, gap) = self.feel(held);
        let danger = gap < 2.4 && self.fight.players[1].doing == Attack;
        if self.push.1 > 0 {
            self.push.1 -= 1;
            self.fight.players[0].pos += self.push.0;
        }
        self.fight.go_on(all, 0, way, gap, danger, fights);
        if self.me().doing == Throw {
            // one who lies was caught
            self.catch(other.health);
        }
        self.look(other.head.unwrap_or(other.position + Vec3::Y * 1.6));
        self.hear();
    }
    /// Where they look, and what the face does.
    fn look(&mut self, at: Vec3) {
        let data = self.data.clone();
        self.fight.players[0].look(&data.all, at + Vec3::Y * 0.1);
        self.fight.players[0].grimace(&data.all, self.fight.ticks);
    }
    /// The other is in the hands from now on.
    fn catch(&mut self, health: i32) {
        self.fight.players[1].hp = LIFE;
        (self.pair, self.caught) = (Some(health), true);
    }
    /// The hands have the other already, without a reach the match has seen: in a hold, or on the floor.
    pub fn holds(&self) -> bool {
        self.caught
    }

    /// What others bump into: a column, which nobody slides under.
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.me();
        if matches!(p.doing, Down | Fall | Throw | Thrown) || self.health <= 0 {
            return vec![];
        }
        let tall = self.data.rig.bind[HEAD].w_axis.y;
        let at = |y: f32| self.position() + Vec3::Y * y * tall;
        [0.3, 0.6, 0.95].map(|y| Sweep { from: at(y), to: at(y), radius: 0.25 }).into()
    }
    /// The parts of the body.
    fn parts(&self) -> Vec<Sweep> {
        const PARTS: [(usize, f32); 13] = [
            (HEAD, 0.16),
            (0, 0.19),
            (HIPS, 0.2),
            (4, 0.09),
            (5, 0.09),
            (10, 0.09),
            (11, 0.09),
            (6, 0.14),
            (7, 0.12),
            (3, 0.1),
            (12, 0.14),
            (13, 0.12),
            (9, 0.1),
        ];
        let bones = self.me().bones(&self.data.all);
        PARTS.map(|(n, radius)| Sweep { from: bones[n].1, to: bones[n].1, radius }).into()
    }

    /// The limbs that strike now, on their way since the last tick, and the hit's bit.
    fn limbs(&self) -> Option<(u32, Vec<Sweep>)> {
        let (f, p) = (self.fighter(), self.me());
        if !matches!(p.doing, Attack | JumpAttack) || self.fight.players[1].untouchable() {
            return None;
        }
        let (bit, parts) = p.strikes(f)?;
        let now = limbs(f, &p.bones(&self.data.all), parts);
        let last = self.last.as_ref().filter(|l| l.0 == p.motion).map(|l| limbs(f, &l.1, parts));
        let from = |k: usize| last.as_ref().and_then(|l| l.get(k)).unwrap_or(&now[k]).0;
        let sweep = |(k, &(to, radius)): (usize, &(Vec3, f32))| Sweep { from: from(k), to, radius };
        Some((bit, now.iter().enumerate().map(sweep).collect()))
    }
    /// The foot on one who lies: which of the list.
    fn stamps(&self) -> Option<usize> {
        let (f, p) = (self.fighter(), self.me());
        let on = p.doing == Stomp && p.struck == 0 && p.frame >= f.frames(p.action)[0];
        let lies = self.fight.players[1].doing == Down && self.fight.players[1].lie < 200;
        Some(usize::from(f.action(p.action).3)).filter(|&s| on && lies && s < f.stomps.len())
    }
    /// How far a motion of being struck carries, and how long it is.
    fn slide(&self, b: &Blow) -> (Impulse, u32) {
        let f = self.fighter();
        let length = f.length(b.reaction.0);
        let last = if b.ticks.is_some() && b.reaction.2 != 255 { length.min(b.reaction.2.into()) } else { length };
        let ticks = b.ticks.map_or(u32::from(last), |t| t.max(1) as u32);
        let travel = f.root(b.reaction.0, last - 1).with_y(0.).distance(f.root(b.reaction.0, 0).with_y(0.));
        (Impulse { speed: 3. * travel / ticks as f32, travel }, ticks)
    }
    /// The attack that goes on, for one who meets it now.
    fn attack(&self, volumes: Vec<Sweep>) -> Option<Attack> {
        let (all, f, a) = (&self.data.all[..], self.fighter(), self.me());
        let attack = f.attack(a.action)?;
        let level = match attack.level {
            _ if a.doing == JumpAttack => Level::Mid,
            1 => Level::High,
            3 => Level::Low,
            _ => Level::Mid,
        };
        let b = &self.fight.players[1];
        let with = |doing: Doing, action: u16| Player { doing, action, frame: 0, ..b.clone() };
        let air = matches!(b.doing, Jump | Fall) || b.height > 0.1;
        let stands = if b.crouching() { common::CROUCH[0] } else { common::STANCE };
        let plain = if b.doing == Attack || b.guarding() { with(Free, stands) } else { b.clone() };
        let counter = if air { b.clone() } else { with(Attack, self.data.blows[1][0]) };
        let plain = blow(all, a, &plain, Some(b.hp))?;
        let counter = blow(all, a, &counter, Some(b.hp))?;
        let guard = Player { face: -a.face, ..with(Free, common::GUARD[usize::from(level == Level::Low)]) };
        let guard = blow(all, a, &guard, None).filter(|b| b.guarded);
        let [(near, stun), (far, longer)] = [&plain, &counter].map(|b| match &b.launch {
            Some(l) => (Impulse { speed: l.drift.length(), travel: flight(l).0 }, 0),
            None => self.slide(b),
        });
        let falls = |b: &Blow| b.launch.is_some() || f.root(b.reaction.0, f.length(b.reaction.0) - 1).y < LOW;
        // how high the hips get over where they were
        let hips = self.data.rig.bind[HIPS].w_axis.y;
        let rise = plain.launch.as_ref().map(|l| {
            let lies = f.root(plain.reaction.0, f.length(plain.reaction.0) / 2).y;
            ((flight(l).1 + lies - hips) / hips).clamp(0., 2.)
        });
        let (back, held) = guard.as_ref().map_or((near, 0), |g| self.slide(g));
        Some(Attack {
            name: self.motion(),
            level,
            damage: share(plain.damage),
            native_damage: attack.damage.into(),
            impulses: Some([near, far, back]),
            turn: None,
            limb: 0,
            // (the kinds of holds are for hands and feet by turns)
            kick: (attack.hold >= 0).then_some(attack.hold % 2 == 1),
            stun: stun.min(LONGEST),
            knockdown: falls(&plain),
            counter_knockdown: falls(&counter),
            rise,
            counter_stun: longer.min(LONGEST),
            guard_stun: held,
            counter_damage: share(counter.damage),
            unblockable: guard.is_none(),
            volumes,
        })
    }
    fn stamp(&self, s: &Stomp) -> Attack {
        let p = self.me();
        let at = |far: f32| on(p.pos + p.face * far, p.floor + 0.2);
        let damage = share(s.damage.iter().sum());
        Attack {
            name: self.motion(),
            level: Level::Ground,
            damage,
            native_damage: s.damage.iter().sum::<u16>().into(),
            impulses: None,
            turn: None,
            limb: 0,
            kick: Some(true),
            stun: 0,
            knockdown: true,
            counter_knockdown: true,
            rise: Some(0.),
            counter_stun: 0,
            guard_stun: 0,
            counter_damage: damage,
            unblockable: true,
            volumes: vec![Sweep { from: at(0.2), to: at(STAMP - 0.3), radius: 0.15 }],
        }
    }
    /// The hit to come of the attack that goes on, and in how many ticks.
    fn windup(&self) -> Option<(Attack, u32)> {
        let (f, p) = (self.fighter(), self.me());
        if !matches!(p.doing, Attack | JumpAttack) {
            return None;
        }
        let list = f.script(p.motion).map(|s| s.0.as_slice()).unwrap_or_default();
        let first = list.iter().map(|h| h[0]).filter(|&n| n > p.frame).min();
        let first = first.or_else(|| Some(f.frames(p.action)[0] + 1).filter(|&n| list.is_empty() && n > p.frame))?;
        Some((self.attack(vec![])?, u32::from(first - p.frame)))
    }

    pub fn view(&self) -> View {
        let (f, p) = (self.fighter(), self.me());
        let down = p.doing == Down;
        let air = !down && (p.airborne() || p.height > 0.1);
        let ducks = p.doing == Attack && f.root(p.motion, p.frame).y < 0.6;
        let attack = match self.limbs() {
            Some((_, volumes)) => self.attack(volumes),
            None => self.stamps().map(|s| self.stamp(&f.stomps[s])),
        };
        let bones = p.bones(&self.data.all);
        View {
            position: self.position(),
            forward: on(p.face, 0.),
            health: self.health,
            crouch: !air && (p.crouching() || (p.doing == Blocked && p.low) || ducks),
            guard: p.guarding() || p.doing == Blocked,
            down: down || (self.health == 0 && !air && bones[HIPS].1.y - p.floor < LOW),
            air,
            attacking: p.doing != Land && p.counter(&self.data.all, -p.face).any(),
            invulnerable: p.untouchable() && !down,
            head: Some(bones[HEAD].1),
            hurt: self.parts(),
            windup: self.windup().filter(|_| attack.is_none()),
            attack,
        }
    }

    pub fn connected(&mut self, h: &Contact) {
        let data = self.data.clone();
        let all = &data.all[..];
        if let Some(s) = self.stamps() {
            self.fight.stamp(all, [0, 1], &all[ME].stomps[s]);
        } else {
            let Some((bit, _)) = self.limbs() else { return };
            let a = self.me().clone();
            // as the match saw them
            let b = &mut self.fight.players[1];
            let stands = usize::from(b.crouching());
            let (doing, action) = match () {
                _ if h.blocked => (Free, common::GUARD[stands]),
                _ if h.counter && b.height <= 0.1 => (Attack, data.blows[1][0]),
                _ if b.guarding() || b.doing == Attack => (Free, [common::STANCE, common::CROUCH[0]][stands]),
                _ => (b.doing, b.action),
            };
            (b.doing, b.action, b.frame) = (doing, action, 0);
            if h.blocked {
                b.face = -a.face;
            }
            let b = b.clone();
            self.fight.strike(all, [0, 1], &a, &b, h.point, bit, Event::None);
            let b = &self.fight.players[1];
            self.sent = (!h.blocked && (b.doing == Fall || h.attack.knockdown)).then_some(0);
            self.stunned = if h.blocked { 0 } else { h.attack.stun };
        }
        // (what a hit starts is heard at once)
        self.fight.script(all, 1);
        self.fight.script(all, 0);
        self.hear();
    }

    pub fn hit(&mut self, h: &Contact, source: &View) {
        let data = self.data.clone();
        let (all, f) = (&data.all[..], &data.all[ME]);
        self.mirror(source);
        let level = match h.attack.level {
            Level::High => 0,
            Level::Mid => 1,
            _ => 2,
        };
        // a hold for this kind of attack: the other is in the hands
        let hand = usize::from(h.attack.kick == Some(true));
        let a = &mut self.fight.players[1];
        (a.doing, a.action) = (Attack, data.blows[level][hand]);
        // (its own frames are not the other's)
        let a = Player { motion: NONE, ..a.clone() };
        let p = self.me();
        if p.holds(all, &a)
            && !h.attack.unblockable
            && let Some(n) = caught(f, p.action, 2 * level as i16 + hand as i16)
        {
            self.fight.players[0].face = -a.face;
            if self.fight.throw(all, 0, 1, n) {
                self.catch(source.health);
                self.fight.script(all, 0);
                return self.hear();
            }
        }
        let away = (self.me().pos - a.pos).normalize_or(a.face);
        let which = if h.blocked { 2 } else { usize::from(h.counter) };
        let travel = h.attack.impulses.map_or(0.3, |i| i[which].travel).clamp(0., 6.);
        let p = &mut self.fight.players[0];
        let behind = p.face.dot(away) > 0.3;
        let (low, air, lies) =
            (p.crouching() || (p.doing == Blocked && p.low), p.airborne() || p.height > 0.1, p.doing == Down);
        let damage = if h.blocked { 0 } else { h.attack.damage };
        self.health = (self.health - damage).max(0);
        p.hp = points(self.health);
        p.by = 1;
        if lies && !h.blocked {
            let up = (p.bones(all)[HIPS].0 * Vec3::Z).y > 0.;
            let act = f.stomps.first().map_or(NONE, |s| s.victim[usize::from(!up)]);
            if act != NONE && f.has(f.action(act).0) {
                p.act(all, Down, act);
            }
            return self.felt();
        }
        let falls = !h.blocked && (h.attack.knockdown || self.health == 0 || air);
        let taken = data.taken[level];
        let kind = if falls { 2 } else { usize::from(damage > 700) };
        let base = if low { react::CROUCH } else { react::STAND };
        // (what fits best first: some rows are empty)
        let rows = match () {
            _ if h.blocked => [react::GUARD + base, react::GUARD, react::GUARD + react::CROUCH],
            _ if air => [react::AIR; 3],
            _ => [base + usize::from(behind), react::STAND + usize::from(behind), react::STAND],
        };
        let of = |row: usize, n: usize| {
            let r = f.reaction(*f.attacks.get(n)?.reactions.get(row)?).filter(|r| f.has(r.0))?;
            (!h.blocked || r.1 == state::GUARD).then_some(r)
        };
        let any = |n: usize| rows.iter().find_map(|&row| of(row, n));
        // (a guard is a guard at any height)
        let found = any(taken[kind]).or_else(|| data.taken.iter().find_map(|t| any(t[0])));
        let Some(r) = found else { return self.hear() };
        let hips = p.from(all).root(p.motion, p.frame).y;
        let start = f.root(r.0, 0).y;
        let last = f.length(r.0) - 1;
        if falls {
            p.react(all, Fall, r, None);
            p.height = (p.height + hips - start).max(0.);
            let up = h.attack.rise.unwrap_or(0.3) * data.rig.bind[HIPS].w_axis.y;
            let rise = (2. * PLAIN[0] * up).sqrt().max(0.04);
            let air = (rise + (rise * rise + 2. * PLAIN[0] * p.height).sqrt()) / PLAIN[0];
            (p.rise, p.drift, p.pull) = (rise, away * travel / air, PLAIN);
            p.juggled += 1;
            p.stun = None;
        } else {
            let stun = if h.blocked { h.attack.guard_stun } else { h.attack.stun }.clamp(1, 120);
            p.react(all, if h.blocked { Blocked } else { Hit }, r, Some(stun as i16));
            // the way that is left after the motion's own
            let end = last.min(if r.2 == 255 { 15 } else { r.2.into() });
            let own = f.root(r.0, end).with_y(0.).distance(f.root(r.0, 0).with_y(0.));
            self.push = (away * (travel - own).clamp(-0.5, 3.) / stun as f32, stun);
            p.low = low;
        }
        p.face = if behind { away } else { -away };
        p.countered = h.counter;
        self.felt();
    }
    /// The cries of a blow that was taken.
    fn felt(&mut self) {
        let data = self.data.clone();
        self.fight.players[1].blow = [NONE; 2];
        self.fight.script(&data.all, 0);
        self.hear();
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.pose(v.position, v.forward);
        if v.health <= 0 || v.down {
            let data = self.data.clone();
            self.fight.players[0].act(&data.all, Down, common::LIE.start);
            self.fight.players[0].was = None;
        }
    }

    /// The throw the hands that are out lead to.
    fn seizes(&self) -> Option<u16> {
        let (f, a, b) = (self.fighter(), self.me(), &self.fight.players[1]);
        let n = a.reaches(f).then(|| a.catches(f, b))??;
        // (nobody is caught in a stun, nor off the floor)
        (!matches!(b.doing, Hit | Fall | Jump | Down) && f.has(f.action(n).0) && f.has(f.action(n + 1).0)).then_some(n)
    }
    pub fn grab(&self, other: &View) -> Option<Grab> {
        self.seizes()?;
        let p = self.me();
        let at = |far: f32| on(p.pos + p.face * far, p.floor + if other.crouch { 0.6 } else { 1.05 });
        let volumes = vec![Sweep { from: at(0.2), to: at(REACH - 0.3), radius: 0.12 }];
        Some(Grab { name: self.motion(), low: other.crouch, volumes })
    }
    pub fn begin_grab(&mut self, other: &View) {
        self.calls.clear();
        self.mirror(other);
        let Some(n) = self.seizes() else { return };
        let data = self.data.clone();
        self.fight.players[0].struck = 1;
        if self.fight.throw(&data.all, 0, 1, n) {
            self.catch(other.health);
        }
    }
    /// `escape`: the other presses what breaks a throw, which nothing does in this game. True when it is over.
    pub fn step_grab(&mut self, _escape: bool) -> bool {
        self.calls.clear();
        self.fight.cues.clear();
        self.caught = false;
        let data = self.data.clone();
        let all = &data.all[..];
        let (way, gap) = self.feel(self.pad);
        let throws = self.me().doing == Throw;
        self.fight.go_on(all, 0, way, gap, false, throws);
        // (a throw that goes on has begun for both of them)
        self.fight.go_on(all, 1, -way, gap, false, false);
        let at = self.fight.players[1].seen(all)[HEAD].1;
        self.look(at);
        self.hear();
        self.me().doing != Throw && self.fight.players[1].doing != Thrown
    }
    pub fn victim(&self) -> View {
        let p = &self.fight.players[1];
        let health = self.pair.map_or(0, |had| had - share(LIFE - p.hp.min(LIFE)));
        View {
            health: health.max(0),
            position: self.stands(1),
            forward: on(p.face, 0.),
            down: matches!(p.doing, Down),
            head: Some(p.seen(&self.data.all)[HEAD].1),
            ..View::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_pak_common::versus::{Phase as Stage, body_overlap, contacts};
    use std::path::PathBuf;

    fn pad(buttons: u8) -> Pad {
        Pad { buttons, ..Pad::default() }
    }
    /// True when the first has the second in the hands.
    fn step(g: &mut [Guest; 2], pads: [Pad; 2]) -> bool {
        let seen = [g[0].view(), g[1].view()];
        for i in 0..2 {
            g[i].step(pads[i], &seen[1 - i], Vec3::X, Stage::Fight);
        }
        let seen = [g[0].view(), g[1].view()];
        for h in contacts([&seen[0], &seen[1]]) {
            g[h.attacker].connected(&h);
            g[1 - h.attacker].hit(&h, &seen[h.attacker]);
        }
        let axis = (seen[1].position - seen[0].position).with_y(0.).normalize_or(Vec3::X);
        let by = axis * body_overlap(&g[0].body(), &g[1].body(), axis) / 2.;
        g[0].shift(-by);
        g[1].shift(by);
        if g[1].holds() {
            // (the first has struck into a hold: the pair the other way round)
            let bare = g[1].victim();
            while !g[1].step_grab(false) {}
            let v = g[1].victim();
            assert!(v.health <= bare.health);
            g[0].release(&v);
            return false;
        }
        let v = g[1].view();
        if g[0].grab(&v).is_some_and(|x| x.touches(&v)) {
            g[0].begin_grab(&v);
        }
        g[0].holds()
    }
    fn place(g: &mut [Guest; 2], apart: f32) {
        let at = [Vec3::X * -apart / 2., Vec3::X * apart / 2.];
        (0..2).for_each(|i| g[i].reset(at[i], at[1 - i]));
        step(g, [pad(0); 2]);
    }
    fn throws(g: &mut [Guest; 2], who: &str, press: &dyn Fn(u32) -> Pad) -> View {
        let long = (0..1500).find(|&t| {
            g[0].steer(press(t), Vec3::X);
            let over = g[0].step_grab(false);
            let (own, theirs) = (g[0].matrices(), g[0].partner_pose());
            assert!(own.iter().chain(&theirs).all(|m| m.is_finite()), "{who}");
            over
        });
        assert!(long.is_some_and(|n| n > 15), "{who}: a throw of {long:?}");
        let v = g[0].victim();
        g[1].release(&v);
        v
    }

    /// `DOA3_ASSETS`: the pack's folder. Everybody stands, strikes, guards, throws, holds, falls, gets up and wins.
    /// Every fall ends flat on the floor of the arena below, past the tower's sign too, and is heard.
    #[test]
    fn a_fall_ends_flat_on_the_floor() -> Result<()> {
        let Some(root) = std::env::var_os("DOA3_ASSETS").map(PathBuf::from) else { return Ok(()) };
        let read = |file: &str| Ok(std::fs::read(root.join(file))?);
        let catalog = || crate::Catalog::parse(&read("manifest.json")?);
        let arenas = catalog()?.arenas;
        let ground = |a: &crate::Arena| {
            let mut g = Ground::open(&a.floor, &read(&a.floor.file)?)?.with(&a.id, &a.things)?;
            g.falls = a.falls.clone();
            Ok::<_, anyhow::Error>(Arc::new(g))
        };
        for from in &arenas {
            for to in from.falls.iter().flat_map(|f| &f.to) {
                let to = arenas.iter().find(|a| a.id == *to).context("no arena")?;
                for behind in [false, true] {
                    let f = catalog()?.fighters.swap_remove(0);
                    f.open(&read)?;
                    let below = ground(to)?;
                    let fall = Plunge::new(f, ground(from)?, below.clone(), behind)?;
                    let (first, last) = (&fall.ticks[0], &fall.ticks[fall.lands]);
                    let letters = below.things.iter().filter(|t| t.kind == LETTER).count() as u32;
                    let high = first.at.y - last.at.y;
                    println!("{} {} {behind}: {} ticks, {high} m", from.id, to.id, fall.ticks.len());
                    ensure!(high > if letters > 0 { 20. } else { 4. }, "only {high} m");
                    ensure!(last.at.y - below.height(flat(last.at)) < 0.01, "in the air");
                    let high = last.bones.iter().map(|b| b.w_axis.y).fold(f32::MIN, f32::max);
                    ensure!(high < 0.6, "{high} m high on the floor");
                    let most = fall.ticks.iter().map(|t| t.broken.count_ones()).max();
                    ensure!(letters == 0 || most == Some(letters + 1), "{most:?} of {letters} letters");
                    ensure!(fall.ticks.iter().any(|t| !t.calls.is_empty()), "silent");
                    // the other comes down once the first lies there, and stands beside them in the end
                    let comes = fall.ticks.iter().position(|t| t.next.is_some()).context("nobody comes after")?;
                    let (from, to) = (fall.ticks[comes].next.as_ref(), fall.ticks.last().and_then(|t| t.next.as_ref()));
                    let (from, to) = from.zip(to).context("the other is gone again")?;
                    let apart = (to.1 - last.at).with_y(0.).length();
                    ensure!(comes >= fall.lands && from.1.y - to.1.y > 5., "{comes}: {} to {}", from.1, to.1);
                    ensure!((to.1.y - below.height(flat(to.1))).abs() < 0.01 && (0.8..2.6).contains(&apart), "{apart}");
                    // and up there they ran at the edge and leapt far over it
                    let (first, over) = (&fall.run[0], fall.run.iter().find(|c| c.1.z > 0.).context("no leap")?);
                    ensure!(
                        (first.1.z + RUN_UP).abs() < 0.1 && first.1.y.abs() < 0.01 && over.1.y > 0.2,
                        "{} {}",
                        first.1,
                        over.1
                    );
                }
            }
        }
        Ok(())
    }

    /// Who says something before the fight moves the lips.
    #[test]
    fn who_speaks_moves_the_lips() -> Result<()> {
        let Some(root) = std::env::var_os("DOA3_ASSETS").map(PathBuf::from) else { return Ok(()) };
        let read = |file: &str| Ok(std::fs::read(root.join(file))?);
        let mut spoke = 0;
        for id in 0..crate::Catalog::parse(&read("manifest.json")?)?.fighters.len() {
            let mut g = Guest::load(crate::Catalog::parse(&read("manifest.json")?)?, id, &read)?;
            let mut other = g.view();
            other.position = Vec3::X * 3.;
            let (long, mut said, mut wide) = (g.enter(Vec3::ZERO, Vec3::X), false, 0f32);
            for _ in 0..long {
                g.step(Pad::default(), &other, Vec3::X, versus::Phase::Intro);
                said |= g.calls().iter().any(|c| c.0.starts_with("line_"));
                wide = wide.max(1. - g.mood()[1][0]);
            }
            ensure!(!said || wide > 0.5, "{} speaks with the mouth shut: {wide}", g.fighter().name);
            println!("{} {said} {wide}", g.fighter().name);
            spoke += usize::from(said);
        }
        ensure!(spoke > 10, "only {spoke} speak");
        Ok(())
    }
    #[test]
    fn everybody_fights() {
        let Some(root) = std::env::var_os("DOA3_ASSETS") else { return };
        let root = &PathBuf::from(root);
        let bad: Vec<String> = std::thread::scope(|s| {
            let part = |k| s.spawn(move || (k..18).step_by(6).flat_map(|id| fights(root, id)).collect::<Vec<_>>());
            let all: Vec<_> = (0..6).map(part).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{} faults\n{}", bad.len(), bad.join("\n"));
    }
    fn fights(root: &std::path::Path, id: usize) -> Vec<String> {
        let mut bad = vec![];
        let read = |f: &str| Ok(std::fs::read(root.join(f))?);
        let catalog = crate::Catalog::parse(&read("manifest.json").unwrap()).unwrap();
        let who = &catalog.fighters[id].name.clone();
        let me = Guest::load(catalog, id, &read).unwrap_or_else(|e| panic!("{who}: {e:#}"));
        let rig = me.rig();
        let bone = |j| rig.bind[rig.slot(j).unwrap()].w_axis.truncate();
        assert!(bone(Joint::HandL).x < -0.1 && bone(Joint::HandR).x > 0.1 && bone(Joint::Head).y > 1.2, "{who}");
        assert!((0.03..0.16).contains(&bone(Joint::FootL).y), "{who}: {}", bone(Joint::FootL));
        let mut g = [me.clone(), me];
        place(&mut g, 2.4);
        (0..40).for_each(|_| _ = step(&mut g, [pad(0); 2]));
        let feet = FEET.map(|n| g[0].matrices()[n].w_axis.y);
        if !feet.iter().all(|y| (0.0..0.4).contains(y)) {
            bad.push(format!("{who}: feet at {feet:?}"));
        }
        assert!(g[0].view().forward.x > 0.99 && g[1].view().forward.x < -0.99);
        let data = g[0].data.clone();
        let (all, f) = (&data.all[..], &data.all[ME]);
        // each attack takes something at some distance from one who stands or ducks, and ends
        let (mut heard, mut lost, mut struck) = (0, vec![], 0);
        for n in 0..f.actions.len() as u16 {
            let Some(attack) = f.attack(n).filter(|a| a.damage > 0 && state::strikes(f.action(n).2)) else { continue };
            // (nobody turns their back here: 0x90 on, and what only set 3 has)
            let of = |k: usize| f.sets[k].iter().any(|c| commands::action(c) == Some(n));
            if !f.can(n) || (0x90..0x96).contains(&n) || (of(3) && !of(20) && !of(21)) {
                continue;
            }
            let mut most = 0;
            for gap in [0.7, 1.0, 1.4, 1.9, 2.6] {
                place(&mut g, gap);
                g[0].fight.players[0].start(all, n);
                // (some follow one who runs away)
                let long = (0..500).find(|_| {
                    step(&mut g, [pad(0); 2]);
                    heard += g[0].calls().len();
                    g[0].free()
                });
                most = most.max(10000 - g[1].health);
                if long.is_none() {
                    bad.push(format!("{who}: {n:x} does not end"));
                }
            }
            struck += usize::from(most > 0);
            if most == 0 {
                lost.push(format!("{n:x}/{}/{}", attack.damage, attack.level));
            }
            if most > 7000 {
                bad.push(format!("{who}: {n:x} takes {most}"));
            }
        }
        // (some spring away, or are for one who lies; what the last one does from afar the disc has no hits for)
        if lost.len() * 5 > struck && who != "Genra" {
            bad.push(format!("{who}: too many miss"));
        }
        println!("{who}: {struck} attacks strike, {} do not: {}", lost.len(), lost.join(" "));
        assert!(heard > 100, "{who}: {heard} sounds");
        // with the pad, and guarded
        for (button, guard) in [(2, false), (2, true), (4, false), (4, true)].map(|(b, g)| (b / 2, g)) {
            let struck = [0.8, 1.4, 2., 2.6].into_iter().any(|gap| {
                place(&mut g, gap);
                (0..60).for_each(|t| {
                    let own = pad(if (12..15).contains(&t) { button } else { 0 });
                    _ = step(&mut g, [own, pad(if guard { 4 } else { 0 })])
                });
                g[1].health < 10000
            });
            // (the last one's kick is a tumble: the disc has no time for it to strike)
            if struck == guard && !(who == "Genra" && button == 2) {
                bad.push(format!("{who}: button {button}, guarded {guard}"));
            }
        }
        // a throw through a guard, and the parts it may go on with
        for more in [false, true] {
            place(&mut g, 0.8);
            let held = (0..60).any(|t| step(&mut g, [pad(if (6..9).contains(&t) { 8 } else { 0 }), pad(4)]));
            if !held {
                bad.push(format!("{who}: no throw, {}", g[0].motion()));
                continue;
            }
            let v = throws(&mut g, who, &|t| pad(if more && t % 12 < 3 { 8 } else { 0 }));
            if v.health > 9500 || v.health < 3000 || v.position.distance(g[0].position()) > 7. {
                bad.push(format!("{who}: thrown to {v:?}"));
            }
            (0..300).for_each(|_| _ = step(&mut g, [pad(0); 2]));
            if !g[0].free() || !g[1].free() || g[1].position().y != 0. {
                bad.push(format!("{who}: after a throw {} {}", g[0].motion(), g[1].motion()));
            }
        }
        // each part of a throw that only the throw buttons lead on to does follow, however long the victim's motion is
        let data = g[0].data.clone();
        let f = &data.all[ME];
        for code in &f.sets[5] {
            let &[6, 3, 0, 0xff, 0x14, a, b, 0x22, c, d] = code.as_slice() else { continue };
            let [from, to] = [[a, b], [c, d]].map(u16::from_be_bytes);
            if f.action(from).2 != state::THROW || ![from, from + 1, to, to + 1].iter().all(|&n| f.has(f.action(n).0)) {
                continue;
            }
            place(&mut g, 0.8);
            let seen = g[1].view();
            g[0].mirror(&seen);
            assert!(g[0].fight.throw(&data.all, 0, 1, from));
            g[0].catch(10000);
            let follows = (0..300).any(|t| {
                g[0].steer(pad(if (5..8).contains(&t) { 8 } else { 0 }), Vec3::X);
                g[0].step_grab(false);
                g[0].me().action == to
            });
            if !follows {
                bad.push(format!("{who}: throw {from:#x} does not go on with {to:#x}"));
            }
        }
        // a hold for each height catches the attack of its kind
        let mut caught_one = 0;
        for n in f.sets[19].iter().filter_map(|c| commands::action(c)).filter(|&n| f.action(n).2 == state::HOLD) {
            for (level, hand) in (0..3).flat_map(|l| [(l, 0), (l, 1)]) {
                if caught(f, n, 2 * level as i16 + hand as i16).is_none() {
                    continue;
                }
                place(&mut g, 0.9);
                let blow = data.blows[level][hand];
                g[0].fight.players[0].start(all, blow);
                let first = g[0].windup().map_or(0, |w| w.1);
                (0..first.saturating_sub(4)).for_each(|_| _ = step(&mut g, [pad(0); 2]));
                g[1].fight.players[0].start(all, n);
                (0..12).for_each(|_| _ = step(&mut g, [pad(0); 2]));
                caught_one += usize::from(g[1].health == 10000);
            }
        }
        // (some take nothing; the last one has none)
        if caught_one < 6 && who != "Genra" {
            bad.push(format!("{who}: {caught_one} holds"));
        }
        // the one who lies: a foot on them, or another throw
        place(&mut g, 0.9);
        let lying = View { down: true, health: 8000, ..g[1].view() };
        // (some leap over one who is so near)
        let stomps: Vec<u16> =
            (0..f.actions.len() as u16).filter(|&n| f.action(n).2 == state::STOMP && f.can(n)).collect();
        let falls = |&n: &u16| {
            place(&mut g, 0.9);
            g[1].release(&lying);
            step(&mut g, [pad(0); 2]);
            g[0].fight.players[0].start(all, n);
            (0..110).for_each(|_| _ = step(&mut g, [pad(0); 2]));
            g[1].health < 8000
        };
        let on = stomps.iter().copied().filter(falls).count();
        println!("{who}: {on} of {} stomps, {caught_one} holds", stomps.len());
        if on * 2 < stomps.len() {
            bad.push(format!("{who}: {on} of {} stomps", stomps.len()));
        }
        assert!(g[0].win(Vec3::ZERO, Vec3::Z) > 60);
        // the entrance moves, and somebody says something
        let (ticks, mut words, mut moved) = (g[0].enter(Vec3::ZERO, Vec3::Z), 0, 0.);
        let first = g[0].matrices();
        for _ in 0..ticks {
            g[0].step(pad(0), &lying, Vec3::X, versus::Phase::Intro);
            words += g[0].calls().iter().filter(|c| c.0.starts_with("line_")).count();
            // (both ways, somebody is before the camera)
            for (eye, target, fov) in [0, 1].map(|seat| g[0].shot(seat).expect("no camera")) {
                let head = g[0].view().head.expect("no head") - eye;
                assert!(head.angle_between(target - eye) < fov && head.length() < 6., "{who} is not in the picture");
            }
            moved = first.iter().zip(g[0].matrices()).map(|(a, b)| a.w_axis.distance(b.w_axis)).fold(moved, f32::max);
        }
        println!("{who}: enters in {ticks} ticks with {words} lines, moves by {moved:.1}");
        // (and the last one nothing to say)
        if moved < 0.1 || (words == 0 && who != "Genra") {
            bad.push(format!("{who} enters with {words} lines, moves by {moved}"));
        }
        // ahead twice and held: the dash becomes the run, without the stance between, and ends at the other
        for apart in [6., 2.4] {
            place(&mut g, apart);
            let ahead = |t| Pad { right: !(4..9).contains(&t), ..pad(0) };
            let mut was = vec![];
            for t in 0..100 {
                step(&mut g, [ahead(t), pad(0)]);
                if was.last() != Some(&g[0].me().action) {
                    was.push(g[0].me().action);
                }
            }
            // (the last one has no motion to stop with)
            let stop = if f.can(common::STOP) { common::STOP } else { common::STANCE };
            if !was.windows(3).any(|w| w == [common::DASH[0], common::RUN, stop]) {
                bad.push(format!("{who}: runs from {apart} as {was:?}"));
            }
        }
        // two who play by themselves hit each other
        place(&mut g, 2.4);
        g.iter_mut().for_each(|g| g.set_cpu(true));
        let mut thrown = 0;
        for _ in 0..5400 {
            if step(&mut g, [pad(0); 2]) {
                throws(&mut g, who, &|_| pad(0));
                thrown += 1;
            }
            if g[0].health.min(g[1].health) <= 0 {
                break;
            }
        }
        if g[0].health.min(g[1].health) > 5000 {
            bad.push(format!("{who}: the computer: {} {}, {thrown} throws", g[0].health, g[1].health));
        }
        bad
    }
}
