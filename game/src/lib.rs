//! Matches with the disc's own moves, here or online, and a motion gallery.
#![cfg_attr(not(feature = "game"), allow(dead_code))] // another pak takes only a part of it
pub mod ambience;
mod camera;
pub mod cloth;
mod commands;
mod data;
pub mod fight;
mod four;
mod glb;
pub mod ground;
mod movie;
mod online;
mod seen;
mod ui;
pub mod view;

use anyhow::{Context, Result, ensure};
use fight::{Cue, Event, Fight, Mode, Rules};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, TouchButton, TouchPlace, button};
use serde::Deserialize;

/// The disc's modes in its order, and what it says of them.
const MENU: [(Option<Mode>, &str); 10] = [
    (Some(Mode::Story), "You will follow the story through the ending"),
    (Some(Mode::Attack), "You'll try to finish the game in the shortest time"),
    (Some(Mode::Survival), "You will fight to maximize your point score"),
    (Some(Mode::Tag), "Two characters join forces and fight as a team"),
    (Some(Mode::Team), "Devise a team and fight against another team"),
    (Some(Mode::Versus), "One player to fight against another"),
    (Some(Mode::Watch), "You can watch computer characters' battle"),
    (Some(Mode::Practice), "You can practice from basic to advanced techniques"),
    (None, "You can watch ending movies"),
    (None, "You can configure the various settings in the game"),
];
const TAG: usize = 3;
const TEAM: usize = 4;
const VERSUS: usize = 5;
const THEATER: usize = 8;
/// The theater's movies are in rows of so many.
const SEATS: usize = 6;
/// So many fighters at most: two teams of five.
const PICKS: usize = 10;
const OPTIONS: usize = 9;
const OPTIONS_LEN: usize = 4;
/// The stage select's: which row of its names and which picture (sheet, column, row), and the arenas there.
type Stage = (usize, [usize; 3], &'static [&'static str]);
const STAGES: [Stage; 16] = [
    (0, [1, 0, 1], &["cas", "cs2", "cas1", "cas2", "cas3", "cas4"]),
    (1, [0, 1, 3], &["chn"]),
    (2, [0, 0, 3], &["hon", "hn2", "hon1"]),
    (3, [1, 0, 0], &["hil", "hl2", "hl21", "hl22"]),
    (4, [0, 1, 2], &["cav"]),
    (5, [0, 0, 0], &["bea"]),
    (5, [0, 1, 0], &["be2"]),
    (6, [0, 1, 1], &["wod"]),
    (7, [0, 0, 2], &["jcs", "jc2", "jc3", "jc32"]),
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
pub struct Catalog {
    pack: String,
    format: u32,
    /// In the order of the disc's sheets of faces.
    pub fighters: Vec<data::Fighter>,
    common: Option<data::Common>,
    pub arenas: Vec<Arena>,
    pub pictures: Vec<Picture>,
    /// Of the menus' pictures (`ui::PICTURES`), once they are loaded.
    #[serde(skip)]
    sizes: Vec<[f32; 2]>,
    pub music: Vec<Song>,
    /// The endings, and `opening` and `staff`. (none in a pak that left them out)
    #[serde(default)]
    pub movies: Vec<Film>,
}
#[derive(Deserialize)]
pub struct Film {
    /// Whose ending it is: the disc's short name.
    pub id: String,
    file: String,
    pub seconds: f32,
}
#[derive(Deserialize)]
pub struct Arena {
    pub name: String,
    pub id: String,
    pub file: String,
    pub floor: Floor,
    pub light: Lights,
    pub falls: Option<ground::Falls>,
    /// What is heard there by itself.
    #[serde(default)]
    sounds: Vec<ambience::Sound>,
    /// What stands there by itself, and the model with the pieces it leaves.
    #[serde(default)]
    pub things: Vec<ground::Post>,
    pub pieces: Option<String>,
}
/// Towards each light and its color, the strongest first; the fog's color and from where to where it thickens.
#[derive(Deserialize)]
pub struct Lights {
    pub ambient: [f32; 3],
    pub lights: Vec<([f32; 3], [f32; 3])>,
    pub fog: Option<([f32; 3], [f32; 2])>,
}
impl Arena {
    fn ground(&self) -> Result<std::sync::Arc<ground::Ground>> {
        let mut g = ground::Ground::open(&self.floor, &read(&self.floor.file)?)?;
        g = g.with(&self.id, &self.things)?;
        g.falls = self.falls.clone();
        if let Some(b) = &self.floor.blind {
            g.blind = Some((b.clone(), read(&b.file)?));
        }
        g.drain = if self.id == "bos" { 60 } else { 0 };
        Ok(g.into())
    }
}
/// See the converter's `stage::Floor`.
#[derive(Deserialize)]
pub struct Floor {
    pub file: String,
    min: [f32; 2],
    step: f32,
    depth: usize,
    base: f32,
    walls: Vec<(f32, f32, f32, f32, u8)>,
    start: [f32; 2],
    /// How high it is there.
    pub high: f32,
    turn: f32,
    /// (paks from before it have none)
    #[serde(default)]
    blind: Option<Blind>,
}
/// Where one cannot see through over the floor: square cells, `side` each way from the corner `min`, a bit for each.
#[derive(Clone, Deserialize)]
pub struct Blind {
    file: String,
    min: [f32; 2],
    step: f32,
    side: usize,
}
fn read(file: &str) -> Result<Vec<u8>> {
    sdk::file(&format!("assets/{file}")).with_context(|| format!("Missing {file}"))
}
#[derive(Deserialize)]
pub struct Picture {
    pub name: String,
    pub file: String,
}
#[derive(Deserialize)]
pub struct Song {
    pub name: String,
    pub file: String,
    #[serde(rename = "loop")]
    pub repeat: Option<[f64; 2]>,
}

impl Catalog {
    fn load() -> Result<Self> {
        Self::parse(&sdk::file("assets/manifest.json").context("Missing converter manifest")?)
    }
    /// The converter's `manifest.json`.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut data: Self = serde_json::from_slice(bytes)?;
        ensure!(
            data.pack == "doa3" && data.format == 4 && data.fighters.len() == 18 && !data.arenas.is_empty(),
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
    /// A fighter's face and an arena's picture: the disc's picture and the part of it. The last fighter has none
    /// (`view::face`), and arenas that no stage has neither.
    pub fn face(&self, id: usize) -> Option<(&str, [u32; 4])> {
        let &(cell, left) = ui::FACES.get(id)?;
        let at = [80 * (cell as u32 % 3) + left as u32, 48 * (cell as u32 / 3 % 2), 60, 48];
        Some((self.picture(&format!("chr{}", cell / 6))?, at))
    }
    pub fn card(&self, arena: &Arena) -> Option<(&str, [u32; 4])> {
        let [sheet, u, v] = STAGES[self.stage(arena)?].1;
        Some((self.picture(&format!("stg{sheet}"))?, [90 * u as u32, 64 * v as u32, 90, 64]))
    }
    fn movie(&self, id: &str) -> Option<usize> {
        self.movies.iter().position(|m| m.id == id)
    }
    /// Whose ending a movie is.
    pub fn star(&self, film: &Film) -> Option<usize> {
        self.fighters.iter().position(|f| f.id == film.id)
    }
    fn picture(&self, name: &str) -> Option<&str> {
        Some(&self.pictures.iter().find(|p| p.name == name)?.file)
    }
    /// Which of the stage select's an arena belongs to.
    pub fn stage(&self, arena: &Arena) -> Option<usize> {
        STAGES.iter().position(|s| s.2.contains(&arena.id.as_str()))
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
    /// Versus, tag and team: how many, and where.
    Party,
    Select(usize),
    Stage,
    Gallery,
    Theater,
    /// Plays one of `Catalog::movies`, and what comes after it.
    Movie(usize, After),
    Battle,
    Clear,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    Title,
    Theater,
    Clear,
}
struct Session {
    page: Page,
    /// The mode, and in its options the row.
    cursor: usize,
    row: usize,
    /// Which way the last choice went, for what slides.
    way: isize,
    options: [usize; OPTIONS_LEN],
    /// Of a fight of two only the first two count; of two teams the sides' in turn.
    picks: [Pick; PICKS],
    /// Which players of a versus fight the computer plays.
    com: [bool; 4],
    online: online::Online,
    /// The stage, its part (0 of the random one: any), and the arena that is.
    stage: usize,
    part: usize,
    arena: usize,
    /// Where the fight has fallen to.
    below: Option<usize>,
    /// Drawn for each fight: which of several arenas below it is.
    lot: u32,
    bout: usize,
    /// Ticks of all the bouts so far.
    clock: u32,
    game: Option<Fight>,
    time: u32,
    /// The same, but nothing sets it back.
    age: u32,
    /// The fighters and the arena as they were chosen: a fight changes them (equal costumes, a ladder, the demo).
    chosen: Option<([Pick; PICKS], usize)>,
    clip: u16,
    /// The theater's.
    seat: usize,
    /// Whether the title showed the opening the last time it was left alone.
    opened: bool,
    paused: bool,
    yaw: f32,
    zoom: f32,
    track: Option<String>,
    ambience: ambience::Ambience,
}
/// The options: what each can be, in the disc's words.
const CHOICES: [(&str, &str, &[&str]); OPTIONS_LEN] = [
    ("DIFFICULTY", "Sets the skill level of computer opponents", &["EASY", "NORMAL", "HARD"]),
    ("MATCH POINT", "Sets the number of rounds one must win", &["1", "2", "3", "4", "5"]),
    ("LIFE GAUGE", "Sets the amount of health", &["SMALLEST", "SMALL", "NORMAL", "LARGE", "LARGEST"]),
    ("ROUND TIME", "Sets the amount of time for a single round", &["30", "40", "60", "99", "NO LIMIT"]),
];
/// Where the options are kept.
const SAVE: &str = "options";
fn options() -> Option<[usize; OPTIONS_LEN]> {
    let saved: Vec<usize> = sdk::saved(SAVE)?.into_iter().map(usize::from).collect();
    saved.try_into().ok().filter(|o: &[usize; OPTIONS_LEN]| o.iter().zip(CHOICES).all(|(&n, c)| n < c.2.len()))
}
/// The four buttons on a touch screen, and those pressed together, which one thumb cannot.
fn touch_buttons() -> Vec<TouchButton> {
    // (they hold a pad's buttons, in the engine's order of these: free, throw, punch, kick)
    let list = [
        (TouchPlace::Left, "P", 4),
        (TouchPlace::Top, "K", 8),
        (TouchPlace::Bottom, "F", 1),
        (TouchPlace::Right, "T", 2),
        (TouchPlace::TopLeft, "P+K", 4 | 8),
        (TouchPlace::BottomRight, "F+K", 1 | 8),
        (TouchPlace::BottomLeft, "F+P+K", 1 | 4 | 8),
    ];
    list.map(|(place, label, buttons)| TouchButton { place, label: label.into(), buttons }).into()
}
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
            options: options().unwrap_or([1, 1, 2, 2]),
            picks: [0, 9, 1, 10, 3, 5, 15, 12, 16, 14].map(|id| Pick { id, costume: 0 }),
            com: [false, true, true, true],
            online: online::Online::load(),
            stage: 0,
            part: 0,
            arena: 0,
            below: None,
            lot: 0,
            bout: 0,
            clock: 0,
            game: None,
            time: 0,
            age: 0,
            chosen: None,
            clip: 0,
            seat: 0,
            opened: false,
            paused: false,
            yaw: 0.34,
            zoom: 3.6,
            track: None,
            ambience: Default::default(),
        }
    }
}
/// The disc's own settings (0x21B4C0): of the music, the effects, the voices.
pub const VOLUMES: [f32; 3] = [0.8, 0.28, 0.21];

/// Thing k of an arena is hit.
fn crash(a: &Arena, k: usize) {
    for (file, volume, _) in a.things.get(k).iter().flat_map(|t| &t.sounds) {
        let path = format!("assets/{file}");
        sdk::sound_file(sdk::SoundFile {
            path: &path,
            volume: volume * VOLUMES[1],
            speed: 1.,
            voice: None,
            loop_at: None,
        });
    }
}
/// `who` the players' fighters are.
fn cue(data: &Catalog, who: &[usize], cue: Cue) {
    // (who cries out is done with their last cry)
    let (bank, id, volume, voice) = match cue {
        Cue::Voice(i, id) => (data.fighters[who[i]].voice.as_str(), id, VOLUMES[2], Some(i as u8)),
        Cue::Common(id) => ("fight_se", id, VOLUMES[1], None),
        Cue::Speech(i, id) => ("line", id, VOLUMES[2], Some(i as u8)),
        Cue::Line(id) => ("line", id, VOLUMES[2], None),
        Cue::Thing(_) => return,
    };
    let path = format!("assets/doa3/sounds/{bank}_{id:03}.flac");
    // the scripts name some that the banks leave empty
    if sdk::file_size(&path).is_some() {
        sdk::sound_file(sdk::SoundFile { path: &path, volume, speed: 1., voice, loop_at: None });
    }
}

impl Session {
    fn go(&mut self, page: Page) {
        self.page = page;
        self.time = 0;
        if !matches!(page, Page::Battle | Page::Clear)
            && let Some(own) = self.chosen.take()
        {
            (self.picks, self.arena) = own;
        }
        self.below = None;
        self.paused = false;
        if matches!(page, Page::Party | Page::Menu | Page::Title) {
            self.part();
        }
        if page != Page::Battle {
            self.game = None;
            sdk::share_keyboard(false);
        }
        sdk::duck(false);
        sdk::release_keys();
    }
    /// The arena one sees.
    fn place(&self, data: &Catalog) -> usize {
        match self.page {
            Page::Title => data.arena("sea"),
            Page::Menu | Page::Options | Page::Party | Page::Theater => data.arena("bea"),
            _ => self.below.unwrap_or(self.arena),
        }
    }
    fn mode(&self) -> Option<Mode> {
        MENU[self.cursor].0
    }
    /// How many fight.
    fn count(&self) -> usize {
        match self.cursor {
            TAG => 4,
            TEAM => 2 * self.online.size,
            VERSUS if self.online.battle > 0 => 4,
            _ => 2,
        }
    }
    /// The page before the fighters' asks who meets, and where.
    fn meets(&self) -> bool {
        matches!(self.cursor, TAG | TEAM | VERSUS)
    }
    /// Whose choice the fighter `pick` is.
    fn owner(&self, pick: usize) -> usize {
        if self.cursor == VERSUS { pick } else { pick % 2 }
    }
    fn rules(&self, mode: Mode) -> Rules {
        let [skill, rounds, life, time] = self.options;
        Rules {
            rounds: match mode {
                Mode::Survival => 1,
                // (as many as there are to beat)
                Mode::Team => self.online.size as u8,
                _ => rounds as u8 + 1,
            },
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
    /// The arena one falls into from here.
    fn next(&self, data: &Catalog) -> Result<Option<usize>> {
        let from = &data.arenas[self.place(data)];
        let Some(falls) = &from.falls else { return Ok(None) };
        // (the tower: down its shaft into the first, out of a window into the last)
        let way = match &self.game {
            Some(f) if from.things.iter().any(|t| t.kind == ground::PANEL) => usize::from(!f.inside()),
            // (Lorelei's places lie below each other: to the one that is ahead)
            Some(f) if from.id.starts_with("cas") => {
                let ahead = |to: &String| {
                    let below = data.arenas.iter().find(|a| a.id == *to);
                    below.map_or(-1., |a| f.heads(a.floor.start.into()))
                };
                let ways = falls.to.iter().map(ahead).enumerate();
                ways.max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |w| w.0)
            }
            _ => self.lot as usize,
        };
        let to = &falls.to[way % falls.to.len()];
        data.arenas.iter().position(|a| a.id == *to).with_context(|| format!("no arena {to}")).map(Some)
    }
    /// The fight goes on in the arena below.
    fn drop(&mut self, data: &Catalog) -> Result<()> {
        let next = self.next(data)?.context("nothing below")?;
        let damage = data.arenas[self.place(data)].falls.as_ref().map_or(0, |f| f.damage);
        self.below = Some(next);
        self.lot = self.lot.rotate_right(5);
        if let Some(f) = &mut self.game {
            f.land(&data.fighters, data.arenas[next].ground()?, damage);
        }
        Ok(())
    }
    fn music(&mut self, data: &Catalog) {
        let name = match self.page {
            Page::Movie(i, _) => format!("movie {i}"),
            Page::Title | Page::Clear => "021".into(),
            Page::Menu | Page::Options | Page::Party | Page::Select(_) | Page::Stage | Page::Theater => "017".into(),
            Page::Gallery => "019".into(),
            // the opponent's song
            Page::Battle => format!("{:03}", data.fighters[self.picks[1].id].song),
        };
        if self.track.as_ref() == Some(&name) {
            return;
        }
        let song = data.music.iter().find(|s| s.name == name);
        let film = if let Page::Movie(i, _) = self.page { data.movies.get(i) } else { None };
        let path = match film {
            Some(m) => Some(format!("assets/{}.flac", m.file)),
            None => song.map(|s| format!("assets/{}", s.file)),
        };
        let loop_at = song.and_then(|s| s.repeat).map_or(0., |r| r[0]);
        sdk::music_file(path.as_deref().map(|path| MusicFile {
            path,
            gain: VOLUMES[0],
            looped: film.is_none(),
            start: 0.,
            loop_at,
        }));
        self.track = Some(name);
    }
    fn start(&mut self, data: &Catalog, mode: Mode) {
        self.chosen.get_or_insert((self.picks, self.arena));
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
        // (nobody looks like another, as long as there are costumes)
        let party = matches!(mode, Mode::Teams | Mode::Free);
        let count = if mode.bench() {
            self.count()
        } else if party {
            4
        } else {
            2
        };
        for i in 1..count {
            let n = data.fighters[self.picks[i].id].costumes.len();
            for _ in 1..n {
                if self.picks[..i].contains(&self.picks[i]) {
                    self.picks[i].costume = cycle(self.picks[i].costume, 1, n);
                }
            }
        }
        let mut fight = Fight::new(mode, &self.picks.map(|p| p.id)[..count], self.rules(mode));
        if party || mode.bench() {
            fight.com = self.com;
        }
        // (over the net all computers need the same: how long this page has been open, not since when they are on)
        fight.seed ^= if self.online.open { self.time } else { sdk::random() as u32 };
        self.lot = fight.seed;
        // (two people here share the keyboard)
        let people = fight.com[..fight.players.len()].iter().filter(|c| !**c).count();
        let share = people > 1 && mode != Mode::Practice && !self.online.open;
        if let Some(was) = self.game.as_ref().filter(|f| mode == Mode::Survival && f.mode == mode && self.bout > 0) {
            // a fifth of the life comes back
            fight.players[0].hp = (was.players[0].hp + was.rules.life / 5).min(was.rules.life);
        }
        self.game = Some(fight);
        sdk::share_keyboard(share);
        self.go(Page::Battle);
    }
    fn tick(&mut self, data: &Catalog, input: &Input) {
        self.age = self.age.wrapping_add(1);
        let place = self.place(data);
        if let Some(f) = self.game.as_mut() {
            self.time = self.time.wrapping_add(1);
            let was = f.paused;
            let event = f.tick(&data.fighters, input);
            let who: Vec<_> = f.players.iter().map(|p| p.fighter).collect();
            for &c in &f.cues {
                match c {
                    Cue::Thing(k) => crash(&data.arenas[place], k),
                    _ => cue(data, &who, c),
                }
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
                    let page = match f.mode {
                        Mode::Demo => Page::Title,
                        _ if self.online.open => Page::Party,
                        _ => Page::Menu,
                    };
                    self.go(page);
                }
                Event::Select => self.go(Page::Select(0)),
                Event::Continue => {
                    let (mode, won) = (f.mode, f.champion() == Some(0));
                    if mode.ladder() && won {
                        self.bout += 1;
                    }
                    if (mode == Mode::Survival && !won)
                        || (mode.ladder() && mode != Mode::Survival && self.bout == LADDER)
                    {
                        // (Ein and Genra have no ending)
                        let ending = data.movie(&data.fighters[self.picks[0].id].id).filter(|_| mode == Mode::Story);
                        self.go(ending.map_or(Page::Clear, |i| Page::Movie(i, After::Clear)));
                    } else {
                        self.start(data, mode);
                    }
                }
                Event::Drop => {
                    if let Err(e) = self.drop(data) {
                        sdk::exit(&format!("{TITLE}: {e:#}"));
                    }
                }
                Event::Hit(side) => {
                    // (the pads go to the people in their order; online each has one)
                    let pad = match self.online.seat {
                        Some(seat) => (seat == side).then_some(0),
                        None => (!f.com[side]).then(|| f.com[..side].iter().filter(|c| !**c).count()),
                    };
                    if let Some(pad) = pad {
                        sdk::rumble(pad as u8, 0.35, 0.35);
                    }
                }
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
            self.online.text(&input.text);
            if let Some(&(_, key)) = input.keys.first() {
                self.press(data, key);
            } else if self.page == Page::Title && self.time == IDLE {
                // the opening and a fight in turn
                self.opened = !self.opened;
                match data.movie("opening").filter(|_| self.opened) {
                    Some(i) => self.go(Page::Movie(i, After::Title)),
                    None => self.demo(data),
                }
            } else if let Page::Movie(i, after) = self.page
                && self.time as f32 / 60. > data.movies[i].seconds
            {
                self.leave(after);
            } else if self.page == Page::Stage && self.time == WAIT {
                self.settle(data);
            }
        }
        self.music(data);
        let heard = self.game.as_ref().filter(|f| self.page == Page::Battle && !f.paused).map(|_| self.place(data));
        self.ambience.tick(heard.map(|i| (i, data.arenas[i].sounds.as_slice())));
    }
    fn leave(&mut self, movie: After) {
        self.go(match movie {
            After::Title => Page::Title,
            After::Theater => Page::Theater,
            After::Clear => Page::Clear,
        });
    }
    /// Two at random, by themselves.
    fn demo(&mut self, data: &Catalog) {
        let n = sdk::random() as usize % 0x10000;
        let id = n % data.fighters.len();
        let two = [id, (id + 5) % data.fighters.len()].map(|id| Pick { id, costume: 0 });
        self.chosen = Some((self.picks, self.arena));
        self.picks[..2].copy_from_slice(&two);
        self.arena = n / data.fighters.len() % data.arenas.len();
        self.start(data, Mode::Demo);
    }
    fn press(&mut self, data: &Catalog, key: Key) {
        let delta = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let aside = matches!(key, Key::Left | Key::Right);
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        let shows = self.cursor == OPTIONS || (self.cursor == THEATER && !data.movies.is_empty());
        let locked = self.page == Page::Menu && confirm && self.mode().is_none() && !shows;
        cue(
            data,
            &[],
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
                _ if confirm && self.cursor == THEATER && shows => self.go(Page::Theater),
                _ if confirm && self.meets() => {
                    self.online.enter(self.cursor);
                    self.go(Page::Party);
                }
                _ if confirm && !locked => self.go(Page::Select(0)),
                _ => {}
            },
            Page::Options => match key {
                Key::Up | Key::Down => self.row = cycle(self.row, delta, CHOICES.len() + 1),
                Key::Back => self.go(Page::Menu),
                _ if self.row < CHOICES.len() => {
                    let o = &mut self.options[self.row];
                    *o = cycle(*o, delta, CHOICES[self.row].2.len());
                    sdk::save(SAVE, &self.options.map(|n| n as u8));
                }
                _ if confirm => {
                    self.clip = 0;
                    self.arena = data.arena("bea");
                    self.go(Page::Gallery);
                }
                _ => {}
            },
            Page::Party => match key {
                Key::Back if !self.online.editing => self.go(Page::Menu),
                _ => {
                    if self.party(key) {
                        self.go(Page::Select(0));
                    }
                }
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
                Key::Button(2) if self.owner(side) > 0 && self.meets() && !self.online.open => {
                    let who = self.owner(side);
                    self.com[who] = !self.com[who];
                }
                Key::Back => self.go(match side.checked_sub(1) {
                    Some(before) => Page::Select(before),
                    None if self.meets() => Page::Party,
                    None => Page::Menu,
                }),
                _ if confirm => match (self.mode(), side) {
                    (Some(mode), _) if mode.ladder() => {
                        (self.bout, self.clock) = (0, 0);
                        self.start(data, mode);
                    }
                    _ if side + 1 < self.count() => self.go(Page::Select(side + 1)),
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
                Key::Back => self.go(Page::Select(self.count() - 1)),
                _ if confirm => {
                    self.settle(data);
                    let mode = match (self.mode(), self.online.battle) {
                        (Some(Mode::Versus), 0) if self.com[1] => Mode::Solo,
                        (Some(Mode::Versus), 1) => Mode::Teams,
                        (Some(Mode::Versus), 2) => Mode::Free,
                        (mode, _) => mode.unwrap_or(Mode::Solo),
                    };
                    self.start(data, mode);
                }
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
            Page::Theater => match key {
                Key::Left | Key::Right => self.seat = cycle(self.seat, delta, data.movies.len()),
                Key::Up | Key::Down => {
                    // (the last row may be shorter)
                    let rows = data.movies.len().div_ceil(SEATS);
                    let to = cycle(self.seat / SEATS, delta, rows) * SEATS + self.seat % SEATS;
                    self.seat = to.min(data.movies.len() - 1);
                }
                Key::Back => self.go(Page::Menu),
                _ if confirm => self.go(Page::Movie(self.seat, After::Theater)),
                _ => {}
            },
            // (nor this by one of the fight before it)
            Page::Movie(_, After::Clear) if self.time < 45 => {}
            Page::Movie(_, after) => self.leave(after),
            // (not by a blow that came too late)
            Page::Clear if self.time < 45 => {}
            Page::Clear => self.go(Page::Menu),
            Page::Battle => {}
        }
    }
}

struct Player {
    data: Catalog,
    session: Session,
    view: view::View,
    movie: Option<movie::Movie>,
}
impl Player {
    fn open() -> Result<Self> {
        let mut data = Catalog::load()?;
        view::pictures(&mut data)?;
        sdk::touch_pad(touch_buttons());
        sdk::one_pass();
        // (the menus have no places for fingers: without the pad nobody gets past the title on a touch screen)
        sdk::touch_menu(false);
        let mut session = Session::default();
        session.go(Page::Title);
        session.music(&data);
        Ok(Self { data, session, view: Default::default(), movie: None })
    }
    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        if let Page::Movie(i, _) = self.session.page {
            let film = &self.data.movies[i];
            if self.movie.as_ref().is_none_or(|m| m.id != film.id) {
                sdk::scene::show(None);
                self.movie = Some(movie::Movie::open(film)?);
            }
            if let Some(m) = &mut self.movie {
                m.play(self.session.time as f32 / 60.)?;
            }
        } else {
            self.movie = None;
            self.view.draw(&self.data, &self.session, size[0] / size[1].max(1.))?;
        }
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
            if p.session.online.open {
                match p.session.sync(&p.data, input) {
                    Some(all) => p.session.tick(&p.data, &all),
                    None => return,
                }
            } else {
                p.session.tick(&p.data, input);
            }
            let s = &mut p.session;
            if let Some(f) = s.game.as_mut().filter(|f| f.ground.is_none()) {
                match p.data.arenas[s.arena].ground() {
                    Ok(g) => {
                        f.stand(g);
                        f.introduce(&p.data.fighters);
                    }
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
#[cfg(feature = "game")]
sdk::game!(App);

#[cfg(test)]
mod tests;
