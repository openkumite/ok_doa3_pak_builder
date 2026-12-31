//! Who fights whom, here or in a room over the net. In a room every computer sends its pad, waits for the others' and
//! plays the same tick, so the menus and matches need no network code of their own.
use crate::{Catalog, OPTIONS_LEN, Page, Session, TAG, TEAM, VERSUS, cycle};
use kumite_sdk::{self as sdk, Input, Key, Room, button::*};

const SAVE: &str = "online";
pub const BATTLES: [&str; 3] = ["1 VS 1", "2 VS 2", "FREE FOR ALL"];
pub const PLACES: [&str; 3] = ["THIS DEVICE", "HOST ONLINE", "JOIN ONLINE"];
/// The page's rows: the battle, where, how many people, the room's code, the server, start.
pub const ROWS: usize = 6;
pub const CODE: usize = 3;
pub const SERVER: usize = 4;

pub struct Online {
    pub row: usize,
    /// Index into `BATTLES` and `PLACES`.
    pub battle: usize,
    pub place: usize,
    /// How many on each side of a team battle.
    pub size: usize,
    /// The mode the page is for.
    pub mode: usize,
    people: usize,
    pub code: [u8; 5],
    pub digit: usize,
    pub server: String,
    pub editing: bool,
    pub note: String,
    /// In a room, and how many are there.
    pub open: bool,
    pub connected: u8,
    /// This computer's player once the game runs.
    pub seat: Option<usize>,
    /// Ticks spent waiting for somebody's pad.
    pub stalled: u32,
    last: [u16; 4],
    /// This computer's own options, while the host's count.
    options: Option<[usize; OPTIONS_LEN]>,
}

impl Online {
    pub fn load() -> Self {
        let saved = sdk::saved(SAVE).and_then(|s| String::from_utf8(s).ok()).filter(|s| !s.is_empty());
        Self {
            row: 0,
            battle: 0,
            place: 0,
            size: 3,
            mode: VERSUS,
            people: 2,
            code: [0; 5],
            digit: 0,
            server: saved.unwrap_or_else(|| sdk::preferences().server),
            editing: false,
            note: String::new(),
            open: false,
            connected: 0,
            seat: None,
            stalled: 0,
            last: [0; 4],
            options: None,
        }
    }
    /// How many people meet in the room. The computer plays the rest.
    pub fn people(&self) -> usize {
        if self.battle == 0 || self.mode != VERSUS { 2 } else { self.people }
    }
    /// Whether a row is for something now.
    pub fn uses(&self, row: usize) -> bool {
        match row {
            // (a tag battle has nothing to choose)
            0 => self.mode != TAG,
            2..=SERVER => self.place > 0,
            _ => true,
        }
    }
    /// The page of a mode opens.
    pub fn enter(&mut self, mode: usize) {
        (self.mode, self.row) = (mode, usize::from(mode == TAG));
        self.note.clear();
    }
    pub fn text(&mut self, text: &str) {
        for c in text.chars().filter(|_| self.editing) {
            if c == '\u{8}' {
                self.server.pop();
            } else if c.is_ascii_graphic() && self.server.len() < 192 {
                self.server.push(c);
            }
        }
    }
    fn edit(&mut self, on: bool) {
        self.editing = on;
        sdk::typing(on);
        if !on {
            sdk::save(SAVE, self.server.as_bytes());
        }
    }
}

/// A room carries nine bits of each pad: the directions, start and four buttons. The others guard.
fn pack(pad: u16) -> u16 {
    let guard = pad & (TARGET | SHOULDERS.iter().sum::<u16>()) != 0;
    pad & (UP | DOWN | LEFT | RIGHT | START | 15) | if guard { 4 } else { 0 }
}

impl Session {
    /// Out of the room, if in one.
    pub fn part(&mut self) {
        let o = &mut self.online;
        if std::mem::take(&mut o.open) {
            sdk::room_leave();
            (o.seat, o.stalled) = (None, 0);
            self.options = o.options.take().unwrap_or(self.options);
            self.com = [false, true, true, true];
        }
    }
    fn fail(&mut self, why: &str) {
        self.go(Page::Party);
        self.online.note = why.into();
    }
    /// A key on the page. True: on to the fighters.
    pub fn party(&mut self, key: Key) -> bool {
        let setup = |o: &Online, options: &[usize]| {
            let all = [o.mode, if o.mode == TEAM { o.size } else { o.battle }, o.people()]
                .into_iter()
                .chain(options.iter().copied());
            all.map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
        };
        let o = &mut self.online;
        if o.editing {
            if matches!(key, Key::Start | Key::Back) {
                o.edit(false);
            }
            return false;
        }
        let by = match key {
            Key::Left => -1,
            Key::Right => 1,
            _ => 0,
        };
        match (key, o.row) {
            // (while the room fills only Back does anything: `sync` sees to it)
            _ if o.open => {}
            (Key::Up | Key::Down, _) => {
                let by = if key == Key::Up { -1 } else { 1 };
                o.row = cycle(o.row, by, ROWS);
                while !o.uses(o.row) {
                    o.row = cycle(o.row, by, ROWS);
                }
            }
            (Key::Left | Key::Right, 0) if o.mode == TEAM => o.size = 1 + cycle(o.size - 1, by, 5),
            (Key::Left | Key::Right, 0) => o.battle = cycle(o.battle, by, BATTLES.len()),
            (Key::Left | Key::Right, 1) => o.place = cycle(o.place, by, PLACES.len()),
            (Key::Left | Key::Right, 2) if o.battle > 0 && o.mode == VERSUS => {
                o.people = 2 + cycle(o.people - 2, by, 3)
            }
            (Key::Left | Key::Right, CODE) => o.digit = cycle(o.digit, by, o.code.len()),
            (Key::Button(n @ (0 | 1)), CODE) => {
                let digit = &mut o.code[o.digit];
                *digit = cycle(usize::from(*digit), if n == 0 { 1 } else { -1 }, 10) as u8;
            }
            (Key::Start | Key::Button(2 | 3), SERVER) => o.edit(true),
            (Key::Start | Key::Button(2 | 3), _) if o.place == 0 => return true,
            (Key::Start | Key::Button(2 | 3), _) => {
                let code: String = o.code.iter().map(|n| char::from(b'0' + n)).collect();
                (o.connected, o.stalled, o.last) = (0, 0, [0; 4]);
                let setup = setup(o, &self.options);
                o.open = sdk::room_open(o.place == 1, &code, Some(&o.server), o.people() as u8, &setup);
                o.options = o.open.then_some(self.options);
                o.note = if o.open { "" } else { "Online play is not possible here" }.into();
            }
            _ => {}
        }
        false
    }
    /// The host's match, from the same state on every computer.
    fn meet(&mut self, setup: &str) -> bool {
        let all: Vec<usize> = setup.split(' ').filter_map(|n| n.parse().ok()).collect();
        let Some((&[mode, battle, people], options)) = all.split_first_chunk() else { return false };
        let Ok(options) = <[usize; OPTIONS_LEN]>::try_from(options) else { return false };
        let fits = options.iter().zip(crate::CHOICES).all(|(&n, c)| n < c.2.len());
        let known = match mode {
            TEAM => (1..=5).contains(&battle) && people == 2,
            TAG => people == 2,
            _ => mode == VERSUS && battle < BATTLES.len(),
        };
        if !known || !(2..=4).contains(&people) || !fits {
            return false;
        }
        self.online.mode = mode;
        if mode == TEAM {
            self.online.size = battle;
        } else if mode == VERSUS {
            self.online.battle = battle;
        }
        self.options = options;
        self.com = std::array::from_fn(|i| i >= people);
        self.picks = Self::default().picks;
        (self.stage, self.part, self.arena, self.bout, self.clock) = (0, 0, 0, 0, 0);
        self.cursor = mode;
        self.go(Page::Select(0));
        true
    }
    /// What everybody did this tick, the same on all computers. None while it is on its way.
    pub fn sync(&mut self, data: &Catalog, input: &Input) -> Option<Input> {
        self.music(data);
        if input.keys.iter().any(|k| k.1 == Key::Back) {
            self.fail("");
            return None;
        }
        let setup = match sdk::room() {
            Room::Failed(why) => {
                self.fail(&why);
                return None;
            }
            Room::Waiting { connected } => {
                self.online.connected = connected;
                return None;
            }
            Room::Playing { seat, setup } => {
                self.online.seat = Some(usize::from(seat));
                setup
            }
        };
        if self.page == Page::Party && !self.meet(&setup) {
            self.fail("The host has another version");
            return None;
        }
        let state = self.picks.iter().fold(self.time, |h, p| h.wrapping_mul(31) ^ (p.id * 8 + p.costume) as u32);
        let state = state ^ self.game.as_ref().map_or(0, |f| f.hash());
        let Some(pads) = sdk::room_advance(pack(input.pads[0]), state) else {
            self.online.stalled += 1;
            return None;
        };
        self.online.stalled = 0;
        // everyone chooses their own fighter; the first player the arena, and the fighters nobody plays
        let turn = match self.page {
            Page::Battle => None,
            Page::Select(side) if !self.com[self.owner(side)] => Some(self.owner(side)),
            _ => Some(0),
        };
        const MENU: [(u16, Key); 9] = [
            (UP, Key::Up),
            (DOWN, Key::Down),
            (LEFT, Key::Left),
            (RIGHT, Key::Right),
            (START, Key::Start),
            (1, Key::Button(0)),
            (2, Key::Button(1)),
            (4, Key::Button(2)),
            (8, Key::Button(3)),
        ];
        let mut keys = vec![];
        for (i, (now, last)) in pads.into_iter().zip(self.online.last).enumerate() {
            if turn.is_none_or(|t| t == i) {
                keys.extend(MENU.iter().filter(|(b, _)| now & !last & b != 0).map(|&(_, k)| (i as u8, k)));
            }
        }
        self.online.last = pads;
        Some(Input { pads, keys, ..Default::default() })
    }
}
