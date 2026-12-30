//! The disc's commands: what was pressed lately (`Ring`), and the matcher that reads the command sets backwards in
//! time from a press. After the game's own (0x1E490, its ops from the table at 0x1E9B0). Directions here are already
//! forward and back, not right and left.

/// Free, punch, kick; below, above, forward, back.
pub const F: u8 = 1;
pub const P: u8 = 2;
pub const K: u8 = 4;
pub const DOWN: u8 = 0x10;
pub const UP: u8 = 0x20;
pub const AHEAD: u8 = 0x40;
pub const BACK: u8 = 0x80;
const ACT: u8 = 0x22;

#[derive(Clone, Copy, Default)]
struct Input {
    frames: i16,
    held: u8,
    new: u8,
}
/// The last 16 states of the pad, and for how many ticks each.
#[derive(Clone, Default)]
pub struct Ring {
    at: [Input; 16],
    newest: usize,
}
pub struct Way {
    pub way: u8,
    pub age: i16,
    pub last: u8,
    pub lasted: i16,
    pub twice: bool,
}
impl Ring {
    /// One tick of the pad.
    pub fn push(&mut self, held: u8) {
        let last = self.at[self.newest];
        if last.held != held {
            self.newest = (self.newest + 1) & 15;
            let way = if held & 0xf0 != last.held & 0xf0 { held & 0xf0 } else { 0 };
            self.at[self.newest] = Input { frames: 0, held, new: held & !last.held & 0xf | way };
        }
        let e = &mut self.at[self.newest];
        e.frames = (e.frames + 1).min(999);
    }
    pub fn held(&self) -> u8 {
        self.at[self.newest].held
    }
    /// The last press of a button at most `within` ticks ago: how long ago, and all pressed together.
    pub fn press(&self, within: i16) -> Option<(i16, u8)> {
        let mut ago = 0;
        for i in 0..15 {
            let e = self.at[(self.newest + 16 - i) & 15];
            ago += e.frames;
            if e.frames == 0 || ago - 1 > within {
                return None;
            }
            if e.new & 0xf != 0 {
                let before = self.at[(self.newest + 15 - i) & 15];
                let both = if before.frames == 1 { before.new & 0xf } else { 0 };
                return Some((ago - 1, e.new & 0xf | both));
            }
        }
        None
    }
    /// The held direction and for how long; the one before it and for how long; whether it is tapped twice.
    pub fn way(&self) -> Way {
        let way = self.held() & 0xf0;
        let mut ages = [0i16; 3];
        let mut ways = [0u8; 3];
        let mut k = 0;
        for i in 0..15 {
            let e = self.at[(self.newest + 16 - i) & 15];
            let w = e.held & 0xf0;
            if i == 0 {
                ways[0] = w;
            } else if w != ways[k] {
                if k == 2 {
                    break;
                }
                k += 1;
                ways[k] = w;
            }
            ages[k] += e.frames;
        }
        let twice = k == 2 && way != 0 && ways == [way, 0, way] && ages[1] < 10 && ages[2] < 12;
        Way { way, age: ages[0], last: ways[1], lasted: ages[1], twice }
    }
}

/// What the commands ask of the fight.
#[derive(Clone, Copy, Default)]
pub struct Now {
    pub action: u16,
    pub frame: i16,
    pub state: u8,
    pub crouching: bool,
    pub guarding: bool,
    /// The two's distance.
    pub gap: f32,
    pub foe: u16,
    pub foe_frame: i16,
    pub foe_state: u8,
    pub foe_down: bool,
}

struct Cursor<'a> {
    ring: &'a Ring,
    code: &'a [u8],
    fail: bool,
    kinds: u8,
    cur: usize,
    budget: i16,
    elapsed: i16,
    pos: i16,
}
impl Cursor<'_> {
    fn at(&self) -> Input {
        self.ring.at[self.cur & 15]
    }
    fn before(&self) -> Input {
        self.ring.at[(self.cur + 15) & 15]
    }
    fn byte(&mut self) -> u8 {
        if let Some((&b, rest)) = self.code.split_first() {
            self.code = rest;
            return b;
        }
        self.fail = true;
        0
    }
    fn word(&mut self) -> u16 {
        u16::from(self.byte()) << 8 | u16::from(self.byte())
    }
    fn pay(&mut self, n: i16) -> bool {
        self.budget -= n;
        self.fail |= self.budget < 0;
        !self.fail
    }
    fn advance(&mut self, n: i16) {
        self.elapsed += n;
        self.pos += n;
        for _ in 0..16 {
            let f = self.at().frames;
            if self.pos < f {
                return;
            }
            self.pos -= f;
            self.cur = (self.cur + 15) & 15;
        }
        self.fail = true;
    }
    fn step_back(&mut self) {
        let rest = self.at().frames - self.pos;
        // (an entry of no length is one that never was)
        if self.at().frames == 0 {
            self.fail = true;
        } else if self.pay(rest) {
            self.elapsed += rest;
            self.pos = 0;
            self.cur = (self.cur + 15) & 15;
        }
    }
    /// To the entry's first tick, where its press is.
    fn step_to_press(&mut self) {
        let rest = self.at().frames - self.pos;
        if rest > 1 && self.pay(rest - 1) {
            self.elapsed += rest - 1;
            self.pos = self.at().frames - 1;
        }
    }
    fn press(&mut self) -> u8 {
        self.step_to_press();
        self.at().new
    }
    /// A press with that of a neighbour of one tick: two buttons a tick apart are together.
    fn together(&mut self) -> u8 {
        self.step_to_press();
        let (c, p) = (self.at(), self.before());
        if c.frames == 1 {
            c.new | if self.cur == self.ring.newest { 0 } else { self.ring.at[(self.cur + 1) & 15].new }
        } else if p.frames == 1 {
            p.new | c.new
        } else {
            c.held & (c.held ^ p.held)
        }
    }
    fn held_for(&self, way: u8) -> i16 {
        let mut n = self.at().frames - self.pos;
        for i in 1..16 {
            let e = self.ring.at[(self.cur + 16 - i) & 15];
            if e.held & 0xf0 != way {
                break;
            }
            n = n.saturating_add(e.frames);
        }
        n
    }
    /// A button after a button, or a direction after a direction, is a tick apart at least.
    fn next(&mut self, code: u8) {
        let kind = if code & 0xf != 0 { 2 } else { 1 };
        if self.kinds & kind != 0 {
            if self.pay(1) {
                self.advance(1);
            }
            self.kinds = 0;
        }
        self.kinds |= kind;
    }
    fn within(&self, frame: i16) -> bool {
        (self.elapsed..=self.elapsed.saturating_add(self.budget)).contains(&frame)
    }
    /// Back until `found` says so; Some(false) fails.
    fn search(&mut self, press: bool, found: impl Fn(u8) -> Option<bool>) {
        while !self.fail {
            let v = if press { self.press() } else { self.at().held };
            match found(v) {
                Some(ok) => {
                    self.fail |= !ok;
                    return;
                }
                None => self.step_back(),
            }
        }
    }

    fn step(&mut self, op: u8, now: &Now) {
        let nibble = |c: u8| if c & 0xf != 0 { 0xf } else { 0xf0 };
        match op {
            0 => self.budget = i16::from(self.byte()),
            1 => {
                let n = i16::from(self.byte());
                if self.pay(n) {
                    self.advance(n);
                }
            }
            2..=5 => {
                let c = self.byte();
                self.next(c);
                let exact = op == 2 || op == 4;
                self.search(op < 4, |v| (if exact { v & nibble(c) == c } else { v & c != 0 }).then_some(true));
            }
            6 | 0xf => {
                let mut c = self.byte();
                let mask = match (c & 8 != 0, op) {
                    (false, _) => nibble(c),
                    (true, 0xf) => {
                        c &= 0xf7;
                        0
                    }
                    _ => {
                        self.fail |= self.at().held & 0xf0 != 0;
                        c &= 7;
                        0xf
                    }
                };
                self.next(c);
                while !self.fail {
                    let v = self.together() & mask;
                    if v == c {
                        return;
                    }
                    if op == 0xf && v != 0 {
                        self.fail = true;
                    } else {
                        self.step_back();
                    }
                }
            }
            7 | 8 => {
                let c = self.byte();
                let n = i16::from(self.byte());
                self.next(c);
                self.search(false, |v| (if op == 7 { v & nibble(c) == c } else { v & c == c }).then_some(true));
                self.fail |= self.held_for(c) < n;
                if !self.fail {
                    self.advance(n);
                }
            }
            9..=0xc => {
                let c = self.byte();
                self.next(c);
                let mask = if op == 0xc { 0xff } else { nibble(c) };
                self.search(op < 0xb, |v| match v & mask {
                    m if (if op == 9 || op == 0xb { m == c } else { m & c == c }) => Some(true),
                    0 => None,
                    _ => Some(false),
                });
            }
            0xd | 0xe => {
                let (a, b) = (self.byte() & 0xf0, self.byte() & 0xf0);
                self.next(a);
                self.search(true, |v| match v & 0xf0 {
                    v if v == a => Some(true),
                    v if (if op == 0xd { v == b } else { v & b == b }) => Some(false),
                    _ => None,
                });
            }
            0x10 => {
                let c = self.byte();
                self.search(false, |v| (v & c == 0).then_some(true));
            }
            0x11 => {
                let c = self.byte();
                self.fail |= self.at().held & c != c;
            }
            // my action, and that the press came while it ran
            0x12 | 0x14 => self.fail |= self.word() != now.action || !self.within(now.frame),
            0x13 | 0x15 => self.fail |= self.word() != now.action,
            0x17 => self.fail |= self.word() != now.foe || !self.within(now.foe_frame),
            0x19 => self.fail |= !now.crouching,
            0x1a => self.fail |= !now.foe_down,
            0x1b | 0x1c | 0x1f | 0x21 | 0x24 | 0x25 => {}
            0x1e => {
                let (a, b) = (i16::from(self.byte()), i16::from(self.byte()));
                self.fail |= !(a..=b).contains(&now.frame);
            }
            0x23 => self.fail |= now.crouching || now.guarding,
            0x26 => self.fail |= self.word() == now.action,
            0x27 => {
                let s = self.byte();
                self.fail |= s != now.foe_state || !self.within(now.foe_frame);
            }
            0x2c => self.fail |= now.state != 0xe,
            0x31 => {
                // nearer than so many tenths of a metre
                // shortcut: only sets the game does not ask here use it, its numbers' meaning is a guess
                let n = [self.byte(), self.byte(), self.byte()];
                self.fail |= now.gap > f32::from(n[0]) * 0.1;
            }
            // how hard buttons are pressed: a digital pad's are not
            0x32..=0x38 => self.fail |= self.byte() != 0,
            // tag battles, one fighter's own states, and what is not known
            _ => self.fail = true,
        }
    }
}

/// The action a command starts.
pub fn action(code: &[u8]) -> Option<u16> {
    match code {
        [.., ACT, hi, lo] => Some(u16::from(*hi) << 8 | u16::from(*lo)),
        _ => None,
    }
}

/// The first command of `set` that fits, read back from `ago` ticks ago.
pub fn find(set: &[Vec<u8>], ring: &Ring, ago: i16, now: &Now, can: impl Fn(u16) -> bool) -> Option<u16> {
    set.iter().find_map(|code| {
        let mut c = Cursor { ring, code, fail: false, kinds: 0, cur: ring.newest, budget: 0, elapsed: 0, pos: 0 };
        c.advance(ago);
        while !c.fail {
            match c.byte() {
                ACT if !c.fail => return Some(c.word()).filter(|&n| can(n)),
                op if !c.fail => c.step(op, now),
                _ => {}
            }
        }
        None
    })
}

/// Which set is for the buttons pressed: from neutral, and (+ 7) after an attack.
pub fn set(buttons: u8) -> usize {
    0x13 + [0, 0, 1, 3, 2, 4, 5, 6][usize::from(buttons & 7)]
}

/// The buttons and direction the computer needs for a command: only for those without conditions but `after`.
pub fn plain(code: &[u8], after: u16) -> bool {
    let mut at = 0;
    while let Some(&op) = code.get(at) {
        let args = match op {
            ACT => return true,
            0x12 | 0x13 => {
                if code.get(at + 1..at + 3) != Some(&after.to_be_bytes()[..]) {
                    return false;
                }
                2
            }
            0..=6 | 9..=0xc | 0xf => 1,
            7 | 8 | 0xd | 0xe => 2,
            0x23 | 0x25 => 0,
            _ => return false,
        };
        at += args + 1;
    }
    false
}
