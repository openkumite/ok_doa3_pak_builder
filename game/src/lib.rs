//! Local matches with the disc's own moves, and a motion gallery.
mod camera;
mod cloth;
mod commands;
mod data;
mod fight;
mod glb;
mod ground;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Cue, Event, Fight, Mode, Rules};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, button};
use serde::Deserialize;

/// The disc's modes in its order, and what it says of them. (Tag, team and theater are locked: not made yet)
const MENU: [(Option<Mode>, &str); 10] = [
    (Some(Mode::Story), "You will follow the story through the ending"),
    (Some(Mode::Attack), "You'll try to finish the game in the shortest time"),
    (Some(Mode::Survival), "You will fight to maximize your point score"),
    (None, "Two characters join forces and fight as a team"),
    (None, "Devise a team and fight against another team"),
    (Some(Mode::Versus), "One player to fight against another"),
    (Some(Mode::Watch), "You can watch computer characters' battle"),
    (Some(Mode::Practice), "You can practice from basic to advanced techniques"),
    (None, "You can watch ending movies"),
    (None, "You can configure the various settings in the game"),
];
const OPTIONS: usize = 9;
/// The stage select's: which row of its names and which picture (sheet, column, row), and the arenas there.
type Stage = (usize, [usize; 3], &'static [&'static str]);
const STAGES: [Stage; 16] = [
    (0, [1, 0, 1], &["cas", "cs2", "cas3", "cas4"]),
    (1, [0, 1, 3], &["chn"]),
    (2, [0, 0, 3], &["hon", "hn2", "hon1"]),
    (3, [1, 0, 0], &["hil", "hl2", "hl21", "hl22"]),
    (4, [0, 1, 2], &["cav"]),
    (5, [0, 0, 0], &["bea"]),
    (5, [0, 1, 0], &["be2"]),
    (6, [0, 1, 1], &["wod"]),
    (7, [0, 0, 2], &["jcs", "jc2", "jc3"]),
    (8, [0, 0, 1], &["snw"]),
    (9, [4, 0, 0], &["oil"]),
    (10, [2, 0, 0], &["pan"]),
    (11, [3, 0, 0], &["sea"]),
    (12, [3, 0, 1], &["dz2"]),
    (13, [2, 0, 1], &["oct"]),
    // random, and whatever else is there
    (14, [5, 0, 0], &[]),
];
const LADDER: usize = 8;
/// The faces are in two rows.
const COLUMNS: usize = 9;
/// Ticks until the title shows a fight, and until a choice is loaded.
const IDLE: u32 = 1500;
const WAIT: u32 = 12;
/// The menus' sounds, of the common ones.
const MOVED: u16 = 0x24;
const CHOSEN: u16 = 0x23;
const LEFT: u16 = 0x29;

#[derive(Deserialize)]
struct Catalog {
    pack: String,
    format: u32,
    /// In the order of the disc's sheets of faces.
    fighters: Vec<data::Fighter>,
    common: Option<data::Common>,
    arenas: Vec<Arena>,
    pictures: Vec<Picture>,
    /// Of the menus' pictures (`ui::PICTURES`), once they are loaded.
    #[serde(skip)]
    sizes: Vec<[f32; 2]>,
    music: Vec<Song>,
}
#[derive(Deserialize)]
struct Arena {
    name: String,
    id: String,
    file: String,
    floor: Floor,
    light: Lights,
    falls: Option<ground::Falls>,
}
/// Towards each light and its color, the strongest first; the fog's color and from where to where it thickens.
#[derive(Deserialize)]
struct Lights {
    ambient: [f32; 3],
    lights: Vec<([f32; 3], [f32; 3])>,
    fog: Option<([f32; 3], [f32; 2])>,
}
impl Arena {
    fn ground(&self) -> Result<std::rc::Rc<ground::Ground>> {
        let mut g = ground::Ground::load(&self.floor)?;
        g.falls = self.falls.clone();
        g.drain = if self.id == "bos" { 60 } else { 0 };
        Ok(g.into())
    }
}
/// See the converter's `stage::Floor`.
#[derive(Deserialize)]
struct Floor {
    file: String,
    min: [f32; 2],
    step: f32,
    depth: usize,
    base: f32,
    walls: Vec<(f32, f32, f32, f32, u8)>,
    start: [f32; 2],
    /// How high it is there.
    high: f32,
    turn: f32,
}
fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("Missing {file}"))
}
#[derive(Deserialize)]
struct Picture {
    name: String,
    file: String,
}
#[derive(Deserialize)]
struct Song {
    name: String,
    file: String,
    #[serde(rename = "loop")]
    repeat: Option<[f64; 2]>,
}

impl Catalog {
    fn load() -> Result<Self> {
        let bytes = sdk::file("assets/manifest.json").context("Missing converter manifest")?;
        let mut data: Self = serde_json::from_slice(&bytes)?;
        ensure!(
            data.pack == "doa3" && data.format == 3 && data.fighters.len() == 18 && !data.arenas.is_empty(),
            "Rebuild this pak from the disc"
        );
        let common = data.common.take().context("Missing the common moves")?;
        data::link(&mut data.fighters, common)?;
        Ok(data)
    }
    fn arena(&self, id: &str) -> usize {
        self.arenas.iter().position(|a| a.id == id).unwrap_or(0)
    }
    /// The arenas of a stage; of the random one those that no other has.
    fn parts(&self, stage: usize) -> Vec<usize> {
        let ids = STAGES[stage].2;
        let known = |id: &str| STAGES.iter().any(|s| s.2.contains(&id));
        let own = |id: &str| if ids.is_empty() { !known(id) } else { ids.contains(&id) };
        (0..self.arenas.len()).filter(|&i| own(&self.arenas[i].id)).collect()
    }
    fn model(&self, p: Pick) -> &String {
        &self.fighters[p.id].costumes[p.costume]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Pick {
    id: usize,
    costume: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Menu,
    Options,
    Select(usize),
    Stage,
    Gallery,
    Battle,
    Clear,
}
struct Session {
    page: Page,
    /// The mode, and in its options the row.
    cursor: usize,
    row: usize,
    /// Which way the last choice went, for what slides.
    way: isize,
    options: [usize; 4],
    picks: [Pick; 2],
    /// Whether the second player of a versus fight is the computer.
    com: bool,
    /// The stage, its part (0 of the random one: any), and the arena that is.
    stage: usize,
    part: usize,
    arena: usize,
    /// Where the fight has fallen to.
    below: Option<usize>,
    bout: usize,
    /// Ticks of all the bouts so far.
    clock: u32,
    game: Option<Fight>,
    time: u32,
    /// The same, but nothing sets it back.
    age: u32,
    clip: u16,
    paused: bool,
    yaw: f32,
    zoom: f32,
    track: Option<String>,
}
/// The options: what each can be, in the disc's words.
const CHOICES: [(&str, &str, &[&str]); 4] = [
    ("DIFFICULTY", "Sets the skill level of computer opponents", &["EASY", "NORMAL", "HARD"]),
    ("MATCH POINT", "Sets the number of rounds one must win", &["1", "2", "3", "4", "5"]),
    ("LIFE GAUGE", "Sets the amount of health", &["SMALLEST", "SMALL", "NORMAL", "LARGE", "LARGEST"]),
    ("ROUND TIME", "Sets the amount of time for a single round", &["30", "40", "60", "99", "NO LIMIT"]),
];
fn cycle(n: usize, delta: isize, len: usize) -> usize {
    (n as isize + delta).rem_euclid(len as isize) as usize
}
impl Default for Session {
    fn default() -> Self {
        Self {
            page: Page::Title,
            cursor: 0,
            row: 0,
            way: 0,
            options: [1, 1, 2, 2],
            picks: [Pick { id: 0, costume: 0 }, Pick { id: 9, costume: 0 }],
            com: true,
            stage: 0,
            part: 0,
            arena: 0,
            below: None,
            bout: 0,
            clock: 0,
            game: None,
            time: 0,
            age: 0,
            clip: 0,
            paused: false,
            yaw: 0.34,
            zoom: 3.6,
            track: None,
        }
    }
}
fn cue(data: &Catalog, cue: Cue) {
    let (bank, id, volume) = match cue {
        Cue::Voice(who, id) => (data.fighters[who].voice.as_str(), id, 0.7),
        Cue::Common(id) => ("fight_se", id, 0.55),
        Cue::Line(id) => ("line", id, 0.9),
    };
    let path = format!("assets/doa3/sounds/{bank}_{id:03}.flac");
    // the scripts name some that the banks leave empty
    if sdk::file_size(&path).is_some() {
        sdk::sound_file(sdk::SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
    }
}

impl Session {
    fn go(&mut self, page: Page) {
        self.page = page;
        self.time = 0;
        self.below = None;
        self.paused = false;
        if page != Page::Battle {
            self.game = None;
            sdk::share_keyboard(false);
        }
        sdk::duck(false);
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
    }
    /// The arena one sees.
    fn place(&self, data: &Catalog) -> usize {
        match self.page {
            Page::Title => data.arena("sea"),
            Page::Menu | Page::Options => data.arena("bea"),
            _ => self.below.unwrap_or(self.arena),
        }
    }
    fn mode(&self) -> Option<Mode> {
        MENU[self.cursor].0
    }
    fn rules(&self, mode: Mode) -> Rules {
        let [skill, rounds, life, time] = self.options;
        Rules {
            rounds: if mode == Mode::Survival { 1 } else { rounds as u8 + 1 },
            life: 120 + 60 * life as u16,
            time: 60 * [30, 40, 60, 99, 0][time],
            skill: skill as u8,
        }
    }
    /// The arena of the chosen stage and part.
    fn settle(&mut self, data: &Catalog) {
        let parts = data.parts(self.stage);
        // (the random stage's first part is any arena at all)
        let (n, first) = if STAGES[self.stage].2.is_empty() { (parts.len() + 1, 1) } else { (parts.len(), 0) };
        self.part %= n.max(1);
        let any = (self.time as usize + 7 * self.picks[0].id + self.arena * 5 + 1) % data.arenas.len();
        self.arena = self.part.checked_sub(first).and_then(|i| parts.get(i).copied()).unwrap_or(any);
    }
    /// The fight goes on in the arena below.
    fn drop(&mut self, data: &Catalog) -> Result<()> {
        let falls = data.arenas[self.place(data)].falls.as_ref().context("nothing below")?;
        let to = &falls.to[self.time as usize % falls.to.len()];
        let next = data.arenas.iter().position(|a| a.id == *to).with_context(|| format!("no arena {to}"))?;
        self.below = Some(next);
        if let Some(f) = &mut self.game {
            f.land(&data.fighters, data.arenas[next].ground()?, falls.damage);
        }
        Ok(())
    }
    fn music(&mut self, data: &Catalog) {
        let name = match self.page {
            Page::Title | Page::Clear => "021".into(),
            Page::Menu | Page::Options | Page::Select(_) | Page::Stage => "017".into(),
            Page::Gallery => "019".into(),
            // the opponent's song
            Page::Battle => format!("{:03}", data.fighters[self.picks[1].id].song),
        };
        if self.track.as_ref() == Some(&name) {
            return;
        }
        let song = data.music.iter().find(|s| s.name == name);
        let path = song.map(|s| format!("assets/{}", s.file));
        let loop_at = song.and_then(|s| s.repeat).map_or(0., |r| r[0]);
        sdk::music_file(path.as_deref().map(|path| MusicFile { path, gain: 0.42, looped: true, start: 0., loop_at }));
        self.track = Some(name);
    }
    fn start(&mut self, data: &Catalog, mode: Mode) {
        if mode.ladder() {
            // everybody else in turn, Genra at the end
            let (hero, boss) = (self.picks[0].id, if self.picks[0].id == 17 { 9 } else { 17 });
            let others = (1..data.fighters.len()).map(|i| (hero + 7 * i) % data.fighters.len()).filter(|&i| i != boss);
            let id = others.take(LADDER - 1).nth(self.bout % LADDER).unwrap_or(boss);
            self.picks[1] = Pick { id, costume: 0 };
            // each stage once, the raid for the last
            self.stage = (hero + self.bout * 4) % (STAGES.len() - 1);
            self.part = 0;
            self.settle(data);
            if self.bout % LADDER == LADDER - 1 {
                self.arena = data.arena("bos");
            }
        }
        if self.picks[0] == self.picks[1] {
            let n = data.fighters[self.picks[1].id].costumes.len();
            self.picks[1].costume = cycle(self.picks[1].costume, 1, n);
        }
        let mut fight = Fight::new(mode, self.picks.map(|p| p.id), self.rules(mode));
        if let Some(was) = self.game.as_ref().filter(|f| mode == Mode::Survival && f.mode == mode && self.bout > 0) {
            // a fifth of the life comes back
            fight.players[0].hp = (was.players[0].hp + was.rules.life / 5).min(was.rules.life);
        }
        self.game = Some(fight);
        sdk::share_keyboard(mode == Mode::Versus);
        self.go(Page::Battle);
    }
    fn tick(&mut self, data: &Catalog, input: &Input) {
        self.age = self.age.wrapping_add(1);
        if let Some(f) = self.game.as_mut() {
            self.time = self.time.wrapping_add(1);
            let was = f.paused;
            let event = f.tick(&data.fighters, input);
            for &c in &f.cues {
                cue(data, c);
            }
            if was != f.paused {
                sdk::duck(f.paused);
                sdk::release_keys();
            }
            if f.phase == fight::Phase::Play && !f.paused {
                self.clock += 1;
            }
            match event {
                Event::Leave => {
                    let page = if f.mode == Mode::Demo { Page::Title } else { Page::Menu };
                    self.go(page);
                }
                Event::Select => self.go(Page::Select(0)),
                Event::Continue => {
                    let (mode, won) = (f.mode, f.winner() == Some(0));
                    if mode.ladder() && won {
                        self.bout += 1;
                    }
                    if (mode == Mode::Survival && !won)
                        || (mode.ladder() && mode != Mode::Survival && self.bout == LADDER)
                    {
                        self.go(Page::Clear);
                    } else {
                        self.start(data, mode);
                    }
                }
                Event::Drop => {
                    if let Err(e) = self.drop(data) {
                        sdk::exit(&format!("{TITLE}: {e:#}"));
                    }
                }
                Event::Hit(side) => sdk::rumble(side as u8, 0.35, 0.35),
                Event::Finish(_) | Event::None => {}
            }
        } else {
            if self.page == Page::Gallery {
                let held = |b| f32::from(u8::from(input.pads.iter().any(|p| p & b != 0)));
                self.yaw += (held(button::RIGHT) - held(button::LEFT)) * 0.045;
                self.zoom = (self.zoom + (held(button::DOWN) - held(button::UP)) * 0.06).clamp(1.6, 9.);
                self.paused |= input.blurred;
            }
            if !self.paused {
                self.time = self.time.wrapping_add(1);
            }
            if let Some(&(_, key)) = input.keys.first() {
                self.press(data, key);
            } else if self.page == Page::Title && self.time == IDLE {
                self.demo(data);
            } else if self.page == Page::Stage && self.time == WAIT {
                self.settle(data);
            }
        }
        self.music(data);
    }
    /// Two at random, by themselves.
    fn demo(&mut self, data: &Catalog) {
        let n = self.time as usize / 7 + self.bout;
        let id = n % data.fighters.len();
        self.picks = [id, (id + 5) % data.fighters.len()].map(|id| Pick { id, costume: 0 });
        self.arena = n * 3 % data.arenas.len();
        self.start(data, Mode::Demo);
    }
    fn press(&mut self, data: &Catalog, key: Key) {
        let delta = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let aside = matches!(key, Key::Left | Key::Right);
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        let locked = self.page == Page::Menu && confirm && self.mode().is_none() && self.cursor != OPTIONS;
        cue(
            data,
            Cue::Common(match key {
                Key::Back => LEFT,
                _ if locked => LEFT,
                _ if confirm => CHOSEN,
                _ => MOVED,
            }),
        );
        match self.page {
            Page::Title => match key {
                Key::Back => sdk::exit(""),
                Key::Button(2) => self.demo(data),
                _ => self.go(Page::Menu),
            },
            Page::Menu => match key {
                Key::Up | Key::Down | Key::Left | Key::Right => {
                    self.cursor = cycle(self.cursor, delta, MENU.len());
                    (self.way, self.time) = (delta, 0);
                }
                Key::Back => self.go(Page::Title),
                _ if confirm && self.cursor == OPTIONS => self.go(Page::Options),
                _ if confirm && !locked => self.go(Page::Select(0)),
                _ => {}
            },
            Page::Options => match key {
                Key::Up | Key::Down => self.row = cycle(self.row, delta, CHOICES.len() + 1),
                Key::Back => self.go(Page::Menu),
                _ if self.row < CHOICES.len() => {
                    let o = &mut self.options[self.row];
                    *o = cycle(*o, delta, CHOICES[self.row].2.len());
                }
                _ if confirm => {
                    self.clip = 0;
                    self.arena = data.arena("bea");
                    self.go(Page::Gallery);
                }
                _ => {}
            },
            Page::Select(side) => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => {
                    let id = self.picks[side].id;
                    let (column, row) = (id % COLUMNS, id / COLUMNS);
                    let id = if aside {
                        row * COLUMNS + cycle(column, delta, COLUMNS)
                    } else {
                        (1 - row) * COLUMNS + column
                    };
                    self.picks[side] = Pick { id, costume: 0 };
                    self.time = 0;
                }
                Key::Button(0 | 1) => {
                    let p = &mut self.picks[side];
                    p.costume = cycle(p.costume, delta, data.fighters[p.id].costumes.len());
                    self.time = 0;
                }
                Key::Button(2) if side == 1 && self.mode() == Some(Mode::Versus) => self.com = !self.com,
                Key::Back => self.go(if side == 0 { Page::Menu } else { Page::Select(0) }),
                _ if confirm => match (self.mode(), side) {
                    (Some(mode), _) if mode.ladder() => {
                        (self.bout, self.clock) = (0, 0);
                        self.start(data, mode);
                    }
                    (_, 0) => self.go(Page::Select(1)),
                    _ => {
                        self.go(Page::Stage);
                        self.settle(data);
                    }
                },
                _ => {}
            },
            Page::Stage => match key {
                Key::Left | Key::Right | Key::Up | Key::Down | Key::Button(0 | 1) => {
                    if aside {
                        (self.stage, self.part) = (cycle(self.stage, delta, STAGES.len()), 0);
                        self.way = delta;
                    } else {
                        let extra = usize::from(STAGES[self.stage].2.is_empty());
                        self.part = cycle(self.part, delta, (data.parts(self.stage).len() + extra).max(1));
                        self.way = 0;
                    }
                    self.time = 0;
                }
                Key::Back => self.go(Page::Select(1)),
                _ if confirm => match self.mode().inspect(|_| self.settle(data)) {
                    Some(Mode::Versus) => self.start(data, if self.com { Mode::Solo } else { Mode::Versus }),
                    mode => self.start(data, mode.unwrap_or(Mode::Solo)),
                },
                _ => {}
            },
            Page::Gallery => match key {
                Key::Back => self.go(Page::Options),
                Key::Start => {
                    let id = cycle(self.picks[0].id, 1, data.fighters.len());
                    (self.picks[0], self.clip, self.time) = (Pick { id, costume: 0 }, 0, 0);
                }
                Key::Button(0 | 1) => {
                    let stride = if self.paused { 10 } else { 1 };
                    let n = data.fighters[self.picks[0].id].actions.len();
                    self.clip = cycle(usize::from(self.clip), delta * stride, n) as u16;
                    self.time = 0;
                }
                Key::Button(2) => self.paused = !self.paused,
                Key::Button(3) => self.arena = cycle(self.arena, 1, data.arenas.len()),
                _ => {}
            },
            Page::Clear => self.go(Page::Menu),
            Page::Battle => {}
        }
    }
}

struct Player {
    data: Catalog,
    session: Session,
    view: view::View,
}
impl Player {
    fn open() -> Result<Self> {
        let mut data = Catalog::load()?;
        view::pictures(&mut data)?;
        let mut session = Session::default();
        session.go(Page::Title);
        session.music(&data);
        Ok(Self { data, session, view: Default::default() })
    }
    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        self.view.draw(&self.data, &self.session, size[0] / size[1].max(1.))?;
        sdk::draw(ui::draw(&self.data, &self.session, size));
        Ok(())
    }
}
struct App(Option<Player>);
const TITLE: &str = "Dead or Alive 3";
impl Game for App {
    fn new() -> Self {
        match Player::open() {
            Ok(g) => Self(Some(g)),
            Err(e) => {
                sdk::exit(&format!("{TITLE}: {e:#}"));
                Self(None)
            }
        }
    }
    fn tick(&mut self, input: &Input) {
        if let Some(p) = &mut self.0 {
            p.session.tick(&p.data, input);
            let s = &mut p.session;
            if let Some(f) = s.game.as_mut().filter(|f| f.ground.is_none()) {
                match p.data.arenas[s.arena].ground() {
                    Ok(g) => f.stand(g),
                    Err(e) => sdk::exit(&format!("{TITLE}: {e:#}")),
                }
            }
        }
    }
    fn draw(&mut self, size: [f32; 2]) {
        if let Some(p) = &mut self.0
            && let Err(e) = p.draw(size)
        {
            sdk::exit(&format!("{TITLE}: {e:#}"));
            self.0 = None;
        }
    }
}
sdk::game!(App);

#[cfg(test)]
mod tests;
