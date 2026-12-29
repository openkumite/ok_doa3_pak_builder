//! Local matches with the disc's own moves, and a motion gallery.
mod commands;
mod data;
mod fight;
mod glb;
mod ground;
mod ui;
mod view;

use anyhow::{Context, Result, ensure};
use fight::{Cue, Event, Fight, Mode};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, button};
use serde::Deserialize;

const MODES: [Mode; 4] = [Mode::Solo, Mode::Versus, Mode::Practice, Mode::Arcade];
const MENU: [&str; 5] = ["VS CPU", "VS PLAYER", "PRACTICE", "ARCADE", "MOTION GALLERY"];
const LADDER: usize = 8;
const COLUMNS: usize = 3;
/// Each fighter's song, in the fighters' order; Ein has none of their own and gets the training's.
const SONGS: [u8; 18] = [0, 14, 1, 7, 3, 5, 15, 12, 19, 6, 16, 13, 8, 9, 2, 11, 10, 4];

#[derive(Deserialize)]
struct Catalog {
    pack: String,
    format: u32,
    /// In the order of the disc's sheets of faces.
    fighters: Vec<data::Fighter>,
    common: Option<data::Common>,
    arenas: Vec<Arena>,
    pictures: Vec<Picture>,
    music: Vec<Song>,
}
#[derive(Deserialize)]
struct Arena {
    name: String,
    file: String,
    floor: Floor,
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
            data.pack == "doa3" && data.format == 1 && data.fighters.len() == 18 && !data.arenas.is_empty(),
            "Rebuild this pak from the disc"
        );
        let common = data.common.take().context("Missing the common moves")?;
        data::link(&mut data.fighters, common)?;
        Ok(data)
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
    Menu,
    Select(usize),
    Stage,
    Gallery,
    Battle,
    Clear,
}
struct Session {
    page: Page,
    cursor: usize,
    picks: [Pick; 2],
    arena: usize,
    bout: usize,
    game: Option<Fight>,
    time: u32,
    clip: u16,
    paused: bool,
    yaw: f32,
    zoom: f32,
    track: Option<String>,
}
fn cycle(n: usize, delta: isize, len: usize) -> usize {
    (n as isize + delta).rem_euclid(len as isize) as usize
}
impl Default for Session {
    fn default() -> Self {
        Self {
            page: Page::Menu,
            cursor: 0,
            picks: [Pick { id: 0, costume: 0 }, Pick { id: 9, costume: 0 }],
            arena: 0,
            bout: 0,
            game: None,
            time: 0,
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
        self.paused = false;
        if page != Page::Battle {
            self.game = None;
            sdk::share_keyboard(false);
        }
        sdk::duck(false);
        sdk::release_keys();
        sdk::touch_menu(page != Page::Battle);
    }
    fn music(&mut self, data: &Catalog) {
        let name = match self.page {
            Page::Menu | Page::Clear => "021".into(),
            Page::Select(_) | Page::Stage => "017".into(),
            Page::Gallery => "019".into(),
            // the opponent's song
            Page::Battle => format!("{:03}", SONGS[self.picks[1].id]),
        };
        if self.track.as_ref() == Some(&name) {
            return;
        }
        // shortcut: the engine repeats from the end of the file, not from the disc's own mark before it
        let song = data.music.iter().find(|s| s.name == name);
        let path = song.map(|s| format!("assets/{}", s.file));
        let loop_at = song.and_then(|s| s.repeat).map_or(0., |r| r[0]);
        sdk::music_file(path.as_deref().map(|path| MusicFile { path, gain: 0.42, looped: true, start: 0., loop_at }));
        self.track = Some(name);
    }
    fn start(&mut self, data: &Catalog, mode: Mode) {
        if mode == Mode::Arcade {
            // everybody else in turn, Genra at the end
            let (hero, boss) = (self.picks[0].id, if self.picks[0].id == 17 { 9 } else { 17 });
            let others = (1..data.fighters.len()).map(|i| (hero + 7 * i) % data.fighters.len()).filter(|&i| i != boss);
            let id = others.take(LADDER - 1).nth(self.bout).unwrap_or(boss);
            self.picks[1] = Pick { id, costume: 0 };
            self.arena = (hero + self.bout * 5) % data.arenas.len();
        }
        if self.picks[0] == self.picks[1] {
            let n = data.fighters[self.picks[1].id].costumes.len();
            self.picks[1].costume = cycle(self.picks[1].costume, 1, n);
        }
        self.game = Some(Fight::new(mode, self.picks.map(|p| p.id)));
        sdk::share_keyboard(mode == Mode::Versus);
        self.go(Page::Battle);
    }
    fn tick(&mut self, data: &Catalog, input: &Input) {
        if let Some(f) = self.game.as_mut() {
            let was = f.paused;
            let event = f.tick(&data.fighters, input);
            for &c in &f.cues {
                cue(data, c);
            }
            if was != f.paused {
                sdk::duck(f.paused);
                sdk::release_keys();
            }
            match event {
                Event::Leave => self.go(Page::Menu),
                Event::Continue => {
                    let mode = f.mode;
                    if mode == Mode::Arcade && f.wins[0] == 2 {
                        self.bout += 1;
                    }
                    if self.bout == LADDER {
                        self.go(Page::Clear);
                    } else {
                        self.start(data, mode);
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
            }
        }
        self.music(data);
    }
    fn press(&mut self, data: &Catalog, key: Key) {
        let delta = if matches!(key, Key::Up | Key::Left | Key::Button(0)) { -1 } else { 1 };
        let confirm = matches!(key, Key::Start | Key::Button(2 | 3));
        match self.page {
            Page::Menu => match key {
                Key::Up | Key::Down | Key::Left | Key::Right => self.cursor = cycle(self.cursor, delta, MENU.len()),
                Key::Back => sdk::exit(""),
                Key::Button(2 | 3) => {
                    self.cursor = 0;
                    self.bout = 0;
                    self.start(data, if key == Key::Button(2) { Mode::Demo } else { Mode::Solo });
                }
                Key::Start | Key::Button(0 | 1) => {
                    self.bout = 0;
                    self.go(Page::Select(0));
                }
                _ => {}
            },
            Page::Select(side) => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => {
                    let step = if matches!(key, Key::Up | Key::Down) { COLUMNS as isize } else { 1 };
                    let id = cycle(self.picks[side].id, delta * step, data.fighters.len());
                    self.picks[side] = Pick { id, costume: 0 };
                    self.time = 0;
                }
                Key::Button(0 | 1) => {
                    let p = &mut self.picks[side];
                    p.costume = cycle(p.costume, delta, data.fighters[p.id].costumes.len());
                    self.time = 0;
                }
                Key::Back => self.go(if side == 0 { Page::Menu } else { Page::Select(0) }),
                _ if confirm => match (self.cursor, side) {
                    (4, _) => {
                        self.clip = 0;
                        self.go(Page::Gallery);
                    }
                    (3, _) => self.start(data, Mode::Arcade),
                    (_, 0) => self.go(Page::Select(1)),
                    _ => self.go(Page::Stage),
                },
                _ => {}
            },
            Page::Stage => match key {
                Key::Left | Key::Right | Key::Up | Key::Down => {
                    self.arena = cycle(self.arena, delta, data.arenas.len())
                }
                Key::Back => self.go(Page::Select(1)),
                _ if confirm => self.start(data, MODES[self.cursor]),
                _ => {}
            },
            Page::Gallery => match key {
                Key::Back | Key::Start => self.go(Page::Select(0)),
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
        let data = Catalog::load()?;
        view::pictures(&data)?;
        let mut session = Session::default();
        session.go(Page::Menu);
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
                match ground::Ground::load(&p.data.arenas[s.arena].floor) {
                    Ok(g) => f.stand(g.into()),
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
