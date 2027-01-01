//! The menus and the fight's bars, of the disc's own pictures at the places it has them: 720 x 480 on a 4:3 picture.
use crate::{
    CHOICES, COLUMNS, Catalog, MENU, OPTIONS, Page, SEATS, STAGES, Session, TAG, TEAM, THEATER,
    fight::{Fight, Mode, PAUSE, POSE, Phase, REPLAY},
    online::{BATTLES, CODE, PLACES, ROWS, SERVER},
};
use glam::{Vec2, Vec3};
use kumite_sdk::Draw;

type Color = [u8; 4];
/// Left, top, right, bottom on a picture.
type Piece = [f32; 4];
const WHITE: Color = [255; 4];
const GREY: Color = [150, 150, 152, 255];
const PANEL: Color = [44, 44, 47, 255];
/// The four players' (`chr9`, `chr11`).
const COLORS: [Color; 4] = [[90, 160, 255, 255], [255, 84, 84, 255], [70, 214, 130, 255], [250, 230, 70, 255]];
/// The pictures of the pack that are used here; a texture's number is its place, from 1 on.
pub const PICTURES: [&str; 100] = [
    "base5", "base6", "base7", "base8", "demo0", "demo1", "demo2", "demo9", "demo10", "cmn0", "cmn1", "cmn2", "cmn3",
    "cmn4", "cmn6", "cmn7", "cmn8", "cmn9", "mod0", "mod1", "mod2", "mod3", "mod4", "mod5", "mod6", "mod7", "mod8",
    "mod9", "mod10", "chr0", "chr1", "chr2", "chr4", "chr5", "chr6", "chr8", "chr9", "chr11", "chr13", "stg0", "stg1",
    "stg2", "stg3", "stg4", "stg5", "stg6", "stg7", "stg8", "stg9", "game0", "game2", "game3", "game9", "game11",
    "game12", "game19", "game21", "game22", "game26", "game27", "plate0", "plate1", "plate2", "plate3", "plate4",
    "plate5", "plate6", "plate7", "plate8", "plate9", "plate10", "plate11", "plate12", "plate13", "plate14", "plate15",
    "plate16", "plate17", "team0", "team4", "team5", "the0", "the1", "the2", "the3", "the4", "the5", "the6", "the7",
    "the8", "the9", "the10", "the11", "the12", "the13", "the14", "the15", "the16", "the17", "the18",
];
/// The texture over a fight, made in `view::pictures`.
pub const CORNERS: u32 = PICTURES.len() as u32 + 1;
/// The face the disc does not have, made there too.
pub const GENRA: u32 = CORNERS + 1;
/// The movie that plays.
pub const MOVIE: u32 = GENRA + 1;
/// The menus' letters: sheet (`base7`, `base8`), place and width; 20 high.
const LETTERS: [(char, u8, f32, f32, f32); 77] = [
    ('A', 0, 0., 1., 15.),
    ('B', 0, 16., 1., 15.),
    ('C', 0, 32., 1., 15.),
    ('D', 0, 48., 1., 15.),
    ('E', 0, 64., 1., 15.),
    ('F', 0, 80., 1., 14.),
    ('G', 0, 95., 1., 15.),
    ('H', 0, 0., 21., 17.),
    ('I', 0, 18., 21., 8.),
    ('J', 0, 27., 21., 14.),
    ('K', 0, 42., 21., 17.),
    ('L', 0, 60., 21., 13.),
    ('M', 0, 74., 21., 19.),
    ('N', 0, 94., 21., 16.),
    ('O', 0, 111., 21., 15.),
    ('P', 0, 0., 41., 14.),
    ('Q', 0, 15., 41., 15.),
    ('R', 0, 31., 41., 16.),
    ('S', 0, 48., 41., 14.),
    ('T', 0, 63., 41., 15.),
    ('U', 0, 79., 41., 15.),
    ('V', 0, 95., 41., 16.),
    ('W', 0, 0., 61., 20.),
    ('X', 0, 21., 61., 18.),
    ('Y', 0, 40., 61., 15.),
    ('Z', 0, 56., 61., 15.),
    ('a', 0, 72., 61., 13.),
    ('b', 0, 86., 61., 13.),
    ('c', 0, 100., 61., 13.),
    ('d', 0, 0., 81., 14.),
    ('e', 0, 15., 81., 13.),
    ('f', 0, 29., 81., 11.),
    ('g', 0, 41., 81., 13.),
    ('h', 0, 55., 81., 13.),
    ('i', 0, 69., 81., 8.),
    ('j', 0, 78., 81., 12.),
    ('k', 0, 91., 81., 14.),
    ('l', 0, 106., 81., 8.),
    ('m', 0, 0., 101., 19.),
    ('n', 0, 20., 101., 13.),
    ('o', 0, 34., 101., 12.),
    ('p', 0, 47., 101., 13.),
    ('q', 0, 61., 101., 12.),
    ('r', 0, 74., 101., 11.),
    ('s', 0, 86., 101., 12.),
    ('t', 0, 99., 101., 10.),
    ('u', 0, 110., 101., 13.),
    ('v', 1, 0., 1., 12.),
    ('w', 1, 13., 1., 18.),
    ('x', 1, 32., 1., 14.),
    ('y', 1, 47., 1., 13.),
    ('z', 1, 61., 1., 11.),
    ('0', 1, 73., 1., 12.),
    ('1', 1, 86., 1., 9.),
    ('2', 1, 96., 1., 13.),
    ('3', 1, 110., 1., 12.),
    ('4', 1, 0., 21., 14.),
    ('5', 1, 15., 21., 13.),
    ('6', 1, 29., 21., 13.),
    ('7', 1, 43., 21., 13.),
    ('8', 1, 57., 21., 12.),
    ('9', 1, 70., 21., 12.),
    (' ', 1, 84., 81., 7.),
    (',', 1, 83., 21., 7.),
    ('.', 1, 91., 21., 6.),
    (':', 1, 0., 41., 7.),
    ('\'', 1, 8., 41., 6.),
    ('"', 1, 15., 41., 11.),
    ('!', 1, 27., 41., 8.),
    ('?', 1, 36., 41., 11.),
    ('+', 1, 48., 41., 10.),
    ('-', 1, 59., 41., 7.),
    ('/', 1, 79., 41., 8.),
    ('(', 1, 111., 41., 8.),
    (')', 1, 0., 61., 9.),
    ('%', 1, 36., 61., 17.),
    ('é', 1, 72., 81., 11.),
];
/// The fight's big ones on `game26`; 48 high.
const BIG: [(char, f32, f32, f32); 39] = [
    ('A', 1., 0., 59.),
    ('B', 62., 0., 47.),
    ('C', 111., 0., 54.),
    ('D', 167., 0., 51.),
    ('E', 220., 0., 46.),
    ('F', 268., 0., 46.),
    ('G', 316., 0., 56.),
    ('H', 374., 0., 53.),
    ('I', 429., 0., 18.),
    ('J', 449., 0., 41.),
    ('K', 1., 48., 56.),
    ('L', 59., 48., 48.),
    ('M', 109., 48., 59.),
    ('N', 170., 48., 50.),
    ('O', 222., 48., 58.),
    ('P', 282., 48., 46.),
    ('Q', 330., 48., 58.),
    ('R', 390., 48., 50.),
    ('S', 442., 48., 49.),
    ('T', 1., 96., 51.),
    ('U', 54., 96., 50.),
    ('V', 106., 96., 55.),
    ('W', 163., 96., 69.),
    ('X', 234., 96., 63.),
    ('Y', 299., 96., 59.),
    ('Z', 360., 96., 48.),
    ('0', 1., 144., 44.),
    ('1', 47., 144., 26.),
    ('2', 75., 144., 43.),
    ('3', 120., 144., 44.),
    ('4', 166., 144., 46.),
    ('5', 214., 144., 44.),
    ('6', 260., 144., 44.),
    ('7', 306., 144., 42.),
    ('8', 350., 144., 44.),
    ('9', 396., 144., 44.),
    ('!', 1., 192., 19.),
    ('?', 22., 192., 48.),
    ('.', 72., 192., 19.),
];
/// Each fighter's row of the styles on `chr6`.
const STYLES: [Option<usize>; 18] = [
    Some(8),
    Some(0),
    Some(9),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(8),
    Some(0),
    Some(8),
    Some(10),
    Some(7),
    Some(1),
    Some(2),
    Some(5),
    Some(6),
    Some(8),
    None,
];
/// Each fighter's face: its cell on the three sheets of 3 x 2, and where it begins in that.
pub const FACES: [(usize, f32); 17] = [
    (0, 8.),
    (1, 13.),
    (2, 10.),
    (3, 8.),
    (4, 7.),
    (5, 13.),
    (6, 3.),
    (15, 9.),
    (16, 10.),
    (7, 10.),
    (8, 10.),
    (9, 8.),
    (10, 5.),
    (11, 13.),
    (12, 6.),
    (13, 10.),
    (14, 10.),
];
/// The two boxes of the select screens.
const BOXES: [[f32; 4]; 2] = [[47., 77., 304., 236.], [368., 77., 304., 236.]];

struct Screen<'a> {
    out: Vec<Draw>,
    data: &'a Catalog,
    /// Of a unit across and down, where the picture begins, and how far left of it the window does.
    scale: [f32; 2],
    left: f32,
    top: f32,
    side: f32,
    /// The controls are on the screen: their names instead of the keyboard's.
    touch: bool,
}
impl Screen<'_> {
    fn xy(&self, x: f32, y: f32) -> [f32; 2] {
        [self.left + x * self.scale[0], self.top + y * self.scale[1]]
    }
    fn rect(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.xy(x, y);
        [x, y, w * self.scale[0], h * self.scale[1]]
    }
    fn bar(&mut self, r: [f32; 4], color: Color) {
        self.out.push(Draw::Rect { at: self.rect(r), round: 0., color });
    }
    /// The whole width of the window.
    fn band(&mut self, y: f32, h: f32, color: Color) {
        self.bar([-self.side, y, 720. + 2. * self.side, h], color);
    }
    fn frame(&mut self, r: [f32; 4], width: f32, color: Color) {
        self.out.push(Draw::Frame { at: self.rect(r), width: width * self.scale[1], color, round: 0. });
    }
    fn part(&self, name: &str, [a, b, c, d]: Piece) -> (u32, [f32; 4]) {
        let i = PICTURES.iter().position(|p| *p == name).unwrap_or(0);
        let [w, h] = self.data.sizes.get(i).copied().unwrap_or([1.; 2]);
        (i as u32 + 1, [a / w, b / h, (c - a) / w, (d - b) / h])
    }
    fn image(&mut self, name: &str, piece: Piece, at: [f32; 4], tint: Color) {
        let (texture, from) = self.part(name, piece);
        self.out.push(Draw::Image { texture, at: self.rect(at), from, tint });
    }
    /// Its light added to what is below.
    fn glow(&mut self, name: &str, piece: Piece, at: [f32; 4], tint: [u8; 3]) {
        let (texture, from) = self.part(name, piece);
        self.out.push(Draw::Light { texture, at: self.rect(at), from, tint });
    }
    /// In its own size.
    fn put(&mut self, name: &str, piece: Piece, x: f32, y: f32, tint: Color) {
        self.image(name, piece, [x, y, piece[2] - piece[0], piece[3] - piece[1]], tint);
    }
    /// A line around (x, y) with the menus' letters; `align`: 0 begins there, 0.5 has its middle there, 1 ends there.
    fn text(&mut self, [x, y]: [f32; 2], align: f32, size: f32, color: Color, text: &str) {
        let find = |c: char| LETTERS.iter().find(|l| l.0 == c);
        let step = |w: f32| (w - 2.) * size;
        let width: f32 = text.chars().filter_map(find).map(|l| step(l.4)).sum();
        let mut x = x - width * align;
        for l in text.chars().filter_map(find) {
            if l.0 != ' ' {
                let at = [x, y - 10. * size, l.4 * size, 20. * size];
                self.image(if l.1 == 0 { "base7" } else { "base8" }, [l.2, l.3, l.2 + l.4, l.3 + 20.], at, color);
            }
            x += step(l.4);
        }
    }
    /// The announcer's words, around the middle.
    fn word(&mut self, y: f32, size: f32, text: &str) {
        let find = |c: char| BIG.iter().find(|l| l.0 == c).map_or((0., 0., 20.), |l| (l.1, l.2, l.3));
        let width: f32 = text.chars().map(|c| (find(c).2 + 1.) * size).sum();
        let mut x = 360. - width / 2.;
        for c in text.chars() {
            let (u, v, w) = find(c);
            if c != ' ' {
                self.image("game26", [u, v, u + w, v + 48.], [x, y - 24. * size, w * size, 48. * size], WHITE);
            }
            x += (w + 1.) * size;
        }
    }

    /// What all menus have at the top: the black band, the game's name running behind it, the light.
    fn head(&mut self, g: &Session) {
        self.band(0., 43., [0, 0, 0, 255]);
        self.image("cmn0", [0., 0., 1., 32.], [-self.side, 43., self.side, 32.], WHITE);
        self.image("cmn0", [0., 0., 256., 32.], [0., 43., 288., 32.], WHITE);
        self.image("cmn0", [0., 32., 256., 64.], [288., 43., 288., 32.], WHITE);
        self.image("cmn0", [0., 64., 128., 96.], [576., 43., 144., 32.], WHITE);
        self.image("cmn0", [126., 64., 127., 96.], [720., 43., self.side, 32.], WHITE);
        let dim = [74, 74, 78];
        self.glow("cmn4", [0., 147., 187., 70.], [360., 0., 187., 70.], dim);
        self.glow("cmn4", [187., 147., 0., 70.], [547., 0., 187., 70.], dim);
        self.glow("cmn2", [0., 0., 256., 62.], [292., 4., 288., 62.], [60; 3]);
        self.glow("cmn2", [0., 62., 73., 124.], [580., 4., 82., 62.], [60; 3]);
        // (it breathes)
        let k = 52 + (14. * (g.time as f32 * 0.04).sin()) as u8;
        self.put("cmn3", [0., 0., 256., 30.], 329., 17., [k, k, k, 255]);
        self.put("cmn3", [0., 30., 100., 60.], 585., 17., [k, k, k, 255]);
    }
    fn title(&mut self, page: Page) {
        match page {
            Page::Select(_) => {
                self.put("cmn6", [0., 0., 256., 36.], 345., 34., WHITE);
                self.put("cmn6", [0., 36., 80., 72.], 601., 34., WHITE);
            }
            Page::Theater => self.put("cmn8", [0., 0., 256., 36.], 383., 34., WHITE),
            Page::Stage => self.put("cmn6", [0., 72., 256., 108.], 388., 34., WHITE),
            _ => self.put("cmn7", [0., 0., 256., 36.], 383., 34., WHITE),
        }
    }
    /// A mode's name; its middle, and how large.
    fn mode(&mut self, i: usize, [x, y]: [f32; 2], center: f32) {
        const WIDE: [f32; 9] = [127., 191., 157., 177., 191., 136., 133., 157., 102.];
        let p = if i == OPTIONS {
            [127., 0., 216., 24.]
        } else {
            let row = 24. * i as f32;
            [0., row, WIDE[i], row + 24.]
        };
        self.put("cmn9", p, x - (p[2] - p[0]) * center, y, WHITE);
    }
    /// The chosen mode at the left of the band.
    fn chosen(&mut self, g: &Session) {
        self.put("cmn1", [0., 0., 256., 32.], 41., 21., WHITE);
        self.mode(g.cursor, [61., 34.], 0.);
    }
    /// A text with the names of buttons, "[P]", as the player has them.
    fn keys(&self, text: &str) -> String {
        const NAMES: [(&str, [&str; 2]); 6] = [
            ("[P]", ["U", "P"]),
            ("[K]", ["I", "K"]),
            ("[F]", ["J", "F"]),
            ("[T]", ["K", "T"]),
            ("[Start]", ["Enter", "START"]),
            ("[Back]", ["Esc", "SELECT"]),
        ];
        NAMES.iter().fold(text.to_owned(), |t, (name, to)| t.replace(name, to[usize::from(self.touch)]))
    }
    fn info(&mut self, text: &str) {
        let text = &self.keys(text);
        self.image("base5", [0., 0., 256., 32.], [-self.side, 430., 720. + 2. * self.side, 32.], WHITE);
        self.image("base6", [0., 0., 1., 20.], [-self.side, 430., self.side, 20.], WHITE);
        self.put("base6", [0., 0., 170., 20.], 0., 430., WHITE);
        self.text([172., 440.], 0., 0.9, WHITE, text);
    }
    /// Five of a round of things, the middle one chosen; `draw` gets which, its middle and how near it is.
    fn ribbon(&mut self, g: &Session, len: usize, step: f32, draw: impl Fn(&mut Self, usize, f32, f32)) {
        let late = g.way as f32 * (1. - g.time as f32 / 10.).max(0.);
        // (the middle one last, over the others)
        for d in [-3, 3, -2, 2, -1, 1, 0] {
            let i = (len as isize * 2 + if d == 0 { 0 } else { d }).rem_euclid(len as isize) as usize;
            let away = d as f32 + late;
            if away.abs() < 2.7 {
                draw(self, i, 360. + away * step, 1. - away.abs().min(1.));
            }
        }
    }

    fn opening(&mut self, g: &Session) {
        self.put("demo10", [0., 0., 512., 64.], 107., 150., [255, 255, 255, 150]);
        self.put("demo9", [0., 0., 512., 64.], 104., 147., WHITE);
        let k = (127. + 127. * (g.time as f32 * 0.07).cos()) as u8;
        self.glow("demo1", [0., 0., 255., 27.], [233., 309., 255., 27.], [k; 3]);
        self.put("demo0", [0., 0., 241., 14.], 240., 316., [255, 255, 255, 105 + k / 2 + 22]);
        self.put("demo2", [0., 0., 256., 16.], 216., 414., WHITE);
        self.put("demo2", [0., 16., 32., 32.], 472., 414., WHITE);
    }
    fn modes(&mut self, g: &Session) {
        self.shade();
        self.head(g);
        self.title(g.page);
        let now = g.cursor;
        self.ribbon(g, MENU.len(), 120., |s, d, x, near| {
            let i = (now + d) % MENU.len();
            let size = 128. * (0.8 + 0.2 * near);
            let light = (130. + 125. * near) as u8;
            s.image(
                &format!("mod{i}"),
                [0., 0., 128., 128.],
                [x - size / 2., 350. - size / 2., size, size],
                [255, 255, 255, light],
            );
            let locked = MENU[i].0.is_none() && i != OPTIONS && !(i == THEATER && !s.data.movies.is_empty());
            if locked {
                s.image("mod10", [0., 0., 64., 64.], [x + 14., 352., 32., 32.], [255, 255, 255, light]);
            }
        });
        self.mode(now, [360., 390.], 0.5);
        self.info(if now == THEATER && self.data.movies.is_empty() {
            "The movies were left out of this pak"
        } else {
            MENU[now].1
        });
    }
    fn theater(&mut self, g: &Session) {
        self.shade();
        self.head(g);
        self.title(g.page);
        self.chosen(g);
        let data = self.data;
        for (i, m) in data.movies.iter().enumerate() {
            let (x, y) = (52. + 105. * (i % SEATS) as f32, 98. + 84. * (i / SEATS) as f32);
            let on = i == g.seat;
            let tint = if on { WHITE } else { [170, 170, 172, 255] };
            if data.star(m).is_some() {
                self.put(&format!("the{i}"), [0., 0., 92., 62.], x, y, tint);
            } else {
                // (the disc's own page has no picture for these two)
                self.bar([x, y, 92., 62.], PANEL);
                self.text([x + 46., y + 31.], 0.5, 0.8, tint, &m.id.to_uppercase());
            }
        }
        if let Some(m) = data.movies.get(g.seat) {
            let (x, y) = (52. + 105. * (g.seat % SEATS) as f32, 98. + 84. * (g.seat / SEATS) as f32);
            self.put("the17", [0., 0., 128., 128.], x - 11., y - 11., WHITE);
            if let Some(who) = data.star(m) {
                let row = 14. * who as f32;
                self.put("chr5", [0., row, 125., row + 14.], 547., 376., WHITE);
            }
            let seconds = m.seconds as u32;
            self.text([672., 402.], 1., 0.8, GREY, &format!("{}:{:02}", seconds / 60, seconds % 60));
        }
        self.info("You can watch ending movies     [Start]  Plays     [Back]  Mode select");
    }
    /// A movie, as wide as it is high enough: its pixels are not square.
    fn movie(&mut self, g: &Session) {
        self.band(-self.top / self.scale[1], 480. + 2. * self.top / self.scale[1], [0, 0, 0, 255]);
        if g.time > 1 {
            let at = self.rect([0., 0., 720., 480.]);
            self.out.push(Draw::Image { texture: MOVIE, at, from: [0., 0., 1., 1.], tint: WHITE });
        }
    }
    /// The picture behind is darker towards its foot.
    fn shade(&mut self) {
        self.band(43., 437., [14, 9, 4, 70]);
        for i in 0..32u8 {
            self.band(176. + 9.5 * f32::from(i), 9.5, [10, 7, 4, 5 * i]);
        }
    }
    /// The grey with its lines, but for the two boxes, where the picture behind is seen.
    fn panel(&mut self, open: [bool; 2]) {
        let wide = self.side;
        let mut cuts = vec![-wide];
        for (_, r) in open.iter().zip(BOXES).filter(|o| *o.0) {
            cuts.extend([r[0], r[0] + r[2]]);
        }
        cuts.push(720. + wide);
        self.band(43., 34., PANEL);
        self.band(313., 167., PANEL);
        for c in cuts.chunks(2) {
            self.bar([c[0], 77., c[1] - c[0], 236.], PANEL);
        }
        for i in 0..102 {
            let y = 72. + 4. * i as f32;
            let line = [255, 255, 255, 9];
            if (76. ..312.).contains(&y) {
                for c in cuts.chunks(2) {
                    self.bar([c[0], y, c[1] - c[0], 1.5], line);
                }
            } else {
                self.band(y, 1.5, line);
            }
        }
        self.glow("cmn4", [0., 147., 187., 0.], [173., 333., 187., 147.], [120; 3]);
        self.glow("cmn4", [187., 147., 0., 0.], [360., 333., 187., 147.], [120; 3]);
    }
    fn select(&mut self, g: &Session, side: usize) {
        let ladder = g.mode().is_some_and(Mode::ladder);
        let two = side > 0 || !ladder;
        // (the third and the fourth take the boxes of the first two)
        let first = side & !1;
        self.panel([true, two]);
        self.head(g);
        self.title(g.page);
        self.chosen(g);
        for (i, r) in BOXES.into_iter().enumerate() {
            let tab: Color = if i == 0 || ladder { [104, 146, 208, 255] } else { [206, 92, 92, 255] };
            let there = i == 0 || two;
            if !there {
                self.bar(r, [22, 22, 24, 255]);
            }
            self.frame([r[0] - 2., r[1] - 2., r[2] + 4., r[3] + 4.], 2., [104, 104, 108, 255]);
            let x = if i == 0 { [0., 116.] } else { [116., 0.] };
            self.image("chr8", [x[0], 0., x[1], 16.], [[46., 558.][i], 77., 116., 16.], tab);
            if !there {
                self.text([665., 84.], 1., 0.8, WHITE, "PROFILE");
                self.profile(g);
                continue;
            }
            let player = first + i;
            let owner = g.owner(player);
            let com = match g.mode() {
                Some(Mode::Watch) => true,
                _ if g.meets() => g.com[owner],
                _ => player > 0,
            };
            let row = if com { 48. } else { 12. * owner as f32 };
            self.put("chr9", [0., row, 82., row + 12.], [54., 584.][i], 78., WHITE);
            if owner != player || g.count() > 4 {
                // which of the side it is
                let n = 10. * (player / 2) as f32;
                self.put("chr13", [n, 48., n + 10., 60.], [142., 570.][i], 78., WHITE);
            }
            if player > side {
                continue;
            }
            let who = g.picks[player];
            let name = 14. * who.id as f32;
            self.put("chr5", [0., name, 125., name + 14.], r[0] + 167., 274., WHITE);
            self.bar([r[0] + 6., 293., 288., 1.], [200, 200, 204, 200]);
            if let Some(row) = STYLES[who.id] {
                let row = 14. * row as f32;
                self.put("chr6", [0., row, 197., row + 14.], r[0] + 9., 297., WHITE);
            }
            if self.data.fighters[who.id].costumes.len() > 1 {
                let x = if i == 0 { 54. } else { 610. };
                self.put("chr4", [0., 0., 37., 12.], x, 98., WHITE);
                let n = who.costume as f32;
                let d = if n < 4. { [82. + 10. * n, 0.] } else { [10. * (n - 4.), 12.] };
                self.put("chr4", [d[0], d[1], d[0] + 10., d[1] + 12.], x + 38., 98., WHITE);
            }
        }
        for (i, (cell, left)) in FACES.iter().enumerate() {
            let [x, y] = Self::cell(i);
            let (u, v) = (80. * (cell % 3) as f32 + left, 48. * (cell / 3 % 2) as f32);
            self.put(&format!("chr{}", cell / 6), [u, v, u + 60., v + 48.], x, y, WHITE);
        }
        let [x, y] = Self::cell(FACES.len());
        let at = self.rect([x, y, 60., 48.]);
        self.out.push(Draw::Image { texture: GENRA, at, from: [0., 0., 1., 1.], tint: WHITE });
        // (the frames are around 60 x 48, their light over it)
        for pick in (0..=side).rev() {
            let [x, y] = Self::cell(g.picks[pick].id);
            let i = g.owner(pick);
            let (u, v) = (78. * (i % 3) as f32, 66. * (i / 3) as f32);
            self.put("chr11", [u, v, u + 78., v + 66.], x - 9., y - 9., WHITE);
        }
        let owner = g.owner(side);
        let turn = if g.com[owner] { 0 } else { owner };
        let own = format!("[P] [K]  Costume     [F]  Player-{} / COM", owner + 1);
        let other = format!("Player-{} chooses a character", turn + 1);
        self.info(match g.online.seat {
            Some(seat) if seat != turn => &other,
            None if owner > 0 && g.meets() => &own,
            _ => "Please choose a character     [P] [K]  Costume",
        });
    }
    fn cell(i: usize) -> [f32; 2] {
        [62. + 67. * (i % COLUMNS) as f32, 320. + 56. * (i / COLUMNS) as f32]
    }
    fn profile(&mut self, g: &Session) {
        let p = &self.data.fighters[g.picks[0].id].profile;
        // (nationality, occupation, birthday, height and weight, sizes, blood type)
        let rows = [
            ("NATIONALITY", 0),
            ("OCCUPATION", 7),
            ("BIRTHDAY", 2),
            ("HEIGHT/WEIGHT", 4),
            ("BODY SIZE", 5),
            ("BLOOD TYPE", 3),
        ];
        for (i, (name, k)) in rows.into_iter().enumerate() {
            let y = 91. + 38. * i as f32;
            self.text([384., y], 0., 0.8, GREY, name);
            self.text([424., y + 18.], 0., 0.95, WHITE, p.get(k).map_or("Unknown", |t| t));
        }
    }
    fn stage(&mut self, g: &Session) {
        self.shade();
        self.head(g);
        self.title(g.page);
        self.chosen(g);
        self.put("stg6", [0., 0., 148., 94.], 57., 86., WHITE);
        let now = g.stage;
        self.ribbon(g, STAGES.len(), 112., |s, d, x, near| {
            let [sheet, u, v] = STAGES[(now + d) % STAGES.len()].1;
            let (u, v) = (90. * u as f32, 64. * v as f32);
            let k = (105. + 150. * near) as u8;
            let (w, h) = (90. * (0.85 + 0.15 * near), 64. * (0.85 + 0.15 * near));
            s.image(
                &format!("stg{sheet}"),
                [u, v, u + 90., v + 64.],
                [x - w / 2., 356. - h / 2., w, h],
                [k, k, k, 255],
            );
        });
        if g.time > 9 || g.way == 0 {
            self.put("stg7", [0., 0., 112., 86.], 304., 313., WHITE);
        }
        self.put("stg9", [0., 0., 32., 24.], 20., 344., WHITE);
        self.put("stg9", [32., 0., 64., 24.], 668., 344., WHITE);
        let row = 14. * STAGES[now].0 as f32;
        self.put("stg8", [0., row, 149., row + 14.], 516., 290., WHITE);
        let any = STAGES[now].2.is_empty() && g.part == 0;
        let parts = self.data.parts(now).len();
        if parts > 1 && !any {
            self.text([664., 274.], 1., 0.8, GREY, &self.data.arenas[g.arena].name);
        }
        self.info(if parts > 1 { "Please select a stage     Up Down  Its parts" } else { "Please select a stage" });
    }
    /// Versus: how many fight, and where.
    fn party(&mut self, g: &Session) {
        self.panel([false; 2]);
        self.head(g);
        self.chosen(g);
        let o = &g.online;
        if o.open {
            self.text([360., 220.], 0.5, 1.2, WHITE, "WAITING FOR THE OTHERS");
            let here = format!("{} of {} players are here", o.connected.max(1), o.people());
            self.text([360., 260.], 0.5, 1., GREY, &here);
            return self.info("[Back]  Leaves the room");
        }
        let code: String = o.code.iter().map(|n| char::from(b'0' + n)).collect();
        let people = o.people().to_string();
        let size = o.size.to_string();
        let first = if o.mode == TEAM { ("TEAM MEMBERS", size.as_str()) } else { ("BATTLE", BATTLES[o.battle]) };
        let rows = [
            first,
            ("PLAY ON", PLACES[o.place]),
            ("PLAYERS", &people),
            ("ROOM CODE", &code),
            ("SERVER", &o.server),
            ("START", ""),
        ];
        const _: () = assert!(ROWS == 6);
        for (i, (name, value)) in rows.into_iter().enumerate() {
            let y = 130. + 44. * i as f32;
            let on = i == o.row;
            let color = if on { WHITE } else { GREY };
            if !o.uses(i) {
                continue;
            }
            if on {
                self.bar([90., y - 15., 540., 30.], [104, 146, 208, 90]);
            }
            self.text([110., y], 0., 1., color, name);
            if i == CODE {
                for (k, c) in value.chars().enumerate() {
                    let color = if on && k == o.digit { [255, 196, 70, 255] } else { color };
                    self.text([456. + 22. * k as f32, y], 0.5, 1., color, &c.to_string());
                }
                continue;
            }
            // (of a long address its end)
            let skip = value.chars().count().saturating_sub(28);
            let end: String = value.chars().skip(skip).chain((i == SERVER && o.editing).then_some('-')).collect();
            self.text([500., y], 0.5, if i == SERVER { 0.8 } else { 1. }, color, &end);
            if on && i < 3 {
                self.put("stg9", [0., 0., 32., 24.], 390., y - 12., WHITE);
                self.put("stg9", [32., 0., 64., 24.], 578., y - 12., WHITE);
            }
        }
        self.info(match o.row {
            _ if !o.note.is_empty() => &o.note,
            0 if o.mode == TEAM => "Please choose the number of team members",
            1 if o.mode == TAG => "Two characters enter the battle as a tag team",
            0 => "One against one, two teams, or everybody against everybody",
            1 => "Here, or with others over the net",
            2 => "People in the room, the same for all. COM plays the rest",
            CODE => "Left Right  Digit     [P] [K]  Changes it. The same for all",
            SERVER if o.editing => "Type its address. [Start]  Done",
            SERVER => "A matchbox server that all reach. [Start]  Changes it",
            _ => "[Start]  Goes on",
        });
    }
    fn options(&mut self, g: &Session) {
        self.panel([false; 2]);
        self.head(g);
        self.image("cmn9", [127., 0., 216., 24.], [470., 33., 141., 38.], WHITE);
        let last = CHOICES.len();
        for i in 0..=last {
            let y = 130. + 44. * i as f32;
            let on = i == g.row;
            let color = if on { WHITE } else { GREY };
            if on {
                self.bar([90., y - 15., 540., 30.], [104, 146, 208, 90]);
            }
            let name = CHOICES.get(i).map_or("MOTION GALLERY", |c| c.0);
            self.text([110., y], 0., 1., color, name);
            if let Some(c) = CHOICES.get(i) {
                self.text([500., y], 0.5, 1., color, c.2[g.options[i]]);
                if on {
                    self.put("stg9", [0., 0., 32., 24.], 390., y - 12., WHITE);
                    self.put("stg9", [32., 0., 64., 24.], 578., y - 12., WHITE);
                }
            }
        }
        self.info(CHOICES.get(g.row).map_or("Shows every motion of every character", |c| c.1));
    }

    fn life(&mut self, f: &Fight, i: usize) {
        // the bar in pieces: from its outer end inwards, on the left; the right one is its mirror
        const PIECES: [(Piece, f32, f32); 3] =
            [([0., 0., 128., 22.], 0., 0.), ([0., 26., 128., 48.], 128., 2.), ([0., 50., 26., 74.], 256., 2.)];
        // (the third and the fourth are below the first two)
        let (right, down) = (i % 2 == 1, 46. * (i / 2) as f32);
        let flip = |x: f32, w: f32| if right { 672. - x - w } else { 48. + x };
        let frame = |s: &mut Self, sheet: &str, k: u8| {
            for (p, x, y) in PIECES {
                let from = if right { [p[2], p[1], p[0], p[3]] } else { p };
                let w = p[2] - p[0];
                s.image(sheet, from, [flip(x, w), 30. + down + y, w, p[3] - p[1]], [255, 255, 255, k]);
            }
        };
        frame(self, "game3", 150);
        let left = f32::from(f.players[i].hp) / f32::from(f.rules.life);
        // it empties from the outer end; both its edges sink a little towards the middle
        let ends = [270. - 260. * left.min(1.), 270.];
        let (from, to) = if left > 0.5 {
            ([88, 214, 208], [142, 236, 176])
        } else if left > 0.25 {
            ([206, 214, 96], [236, 232, 140])
        } else {
            ([226, 70, 44], [246, 140, 70])
        };
        for k in 0..if left > 0. { 10 } else { 0 } {
            let at = |k: f32| ends[0] + (ends[1] - ends[0]) * k / 10.;
            // (a little under the next one, for no line between them)
            let (a, b) = (at(k as f32), (at(k as f32 + 1.) + 1.5).min(ends[1]));
            let down = |x: f32| 30. + down + 3. * x / 256.;
            // (its ends are slanted)
            let slant = |x: f32| 6. * ((x - 200.) / 70.).clamp(0., 1.) + 4. * ((40. - x) / 40.).clamp(0., 1.);
            let mut corners = vec![
                (a, down(a) + 5.),
                (b, down(b) + 5.),
                (b + slant(b), down(b) + 14.),
                (a + slant(a), down(a) + 14.),
            ];
            if right {
                corners.reverse();
            }
            let t = (a / 270. * 255.) as i32;
            let color = [0, 1, 2].map(|c| (from[c] + (to[c] - from[c]) * t / 255) as u8);
            let corners = corners.into_iter().map(|(x, y)| self.xy(flip(x, 0.), y)).collect();
            self.out.push(Draw::Polygon { corners, color: [color[0], color[1], color[2], 255] });
        }
        frame(self, "game2", 255);
        let plate = format!("plate{}", f.players[i].fighter);
        // (they are all as wide as the picture, the letters at its left: the right one ends where they do)
        let wide = PLATES[f.players[i].fighter];
        let tint = if f.players.len() > 2 { COLORS[i] } else { [214, 214, 218, 255] };
        self.put(&plate, [0., 0., wide, 16.], if right { 662. - wide } else { 58. }, 51. + down, tint);
        if f.mode.bench() {
            self.bench(f, i, down);
        }
        // (a team's rounds are at its first)
        let team = f.players[i].team;
        for k in 0..if f.players[..i].iter().any(|p| p.team == team) { 0 } else { f.rules.rounds } {
            let x = 39. + 22. * f32::from(k);
            let x = if right { 360. + x } else { 360. - x };
            if f.wins[team] > k {
                self.out.push(Draw::Rect {
                    at: self.rect([x - 5.5, 61. + down, 11., 11.]),
                    round: 5.5 * self.scale[1],
                    color: [255, 196, 70, 255],
                });
            }
            self.put("game2", [26., 49., 43., 67.], x - 8.5, 57.5 + down, WHITE);
        }
    }
    /// Who waits on side `i`: in a tag battle the partner's life, and what can come back; in a team battle their faces.
    fn bench(&mut self, f: &Fight, i: usize, down: f32) {
        let right = i == 1;
        if f.mode == Mode::Tag {
            let Some(w) = f.bench[i].first() else { return };
            let life = f32::from(f.rules.life);
            let mut bar = |from: f32, to: f32, y: f32, h: f32, color: Color| {
                // (it empties from the outer end, as the big one)
                let (a, b) = (176. * (1. - to), 176. * (1. - from));
                let x = if right { 662. - b } else { 58. + a };
                self.bar([x, y + down, b - a, h], color);
            };
            bar(0., 1., 74., 9., [0, 0, 0, 170]);
            bar(0., f32::from(w.rest) / life, 75.5, 6., [150, 40, 32, 255]);
            bar(0., f32::from(w.hp) / life, 75.5, 6., [112, 220, 190, 255]);
            let wide = PLATES[w.fighter];
            let tint = if w.hp > 0 { [190, 190, 194, 255] } else { [110, 110, 114, 255] };
            let x = if right { 662. - wide * 0.8 } else { 58. };
            self.image(&format!("plate{}", w.fighter), [0., 0., wide, 16.], [x, 85. + down, wide * 0.8, 12.8], tint);
            return;
        }
        for (k, w) in f.bench[i].iter().enumerate() {
            let at = 58. + 40. * k as f32;
            let r = [if right { 684. - at } else { at }, 72. + down, 36., 28.8];
            self.face(w.fighter, r, WHITE);
            self.frame(r, 1., [200, 200, 204, 220]);
        }
    }
    fn face(&mut self, fighter: usize, r: [f32; 4], tint: Color) {
        match FACES.get(fighter) {
            Some(&(cell, left)) => {
                let (u, v) = (80. * (cell % 3) as f32 + left, 48. * (cell / 3 % 2) as f32);
                self.image(&format!("chr{}", cell / 6), [u, v, u + 60., v + 48.], r, tint);
            }
            None => {
                let at = self.rect(r);
                self.out.push(Draw::Image { texture: GENRA, at, from: [0., 0., 1., 1.], tint });
            }
        }
    }
    /// After a team battle: who fought, who is out, and whom each side has beaten.
    fn teams(&mut self, g: &Session, f: &Fight) {
        let Some(won) = f.champion() else { return };
        self.band(0., 480., [0, 0, 0, 150]);
        for (part, x) in [([0., 0., 256., 14.], 187.), ([0., 14., 88., 28.], 443.)] {
            self.put("team0", part, x, 60., WHITE);
        }
        for side in 0..2 {
            let y = 130. + 130. * side as f32;
            let beaten = usize::from(f.wins[side]);
            let out = usize::from(f.wins[1 - side]);
            let (x, piece) = if !f.alone() {
                (60., if side == 0 { [6., 66., 160., 95.] } else { [6., 66., 128., 95.] })
            } else {
                (60., if won == 0 { [6., 2., 166., 31.] } else { [6., 34., 188., 63.] })
            };
            if !f.alone() {
                self.put("team4", piece, x, y, WHITE);
                if side == 1 {
                    self.put("team4", [174., 66., 206., 95.], x + 126., y, WHITE);
                }
                if won == side {
                    self.put("team5", [4., 4., 104., 32.], x + 170., y, WHITE);
                }
            } else if side == 0 {
                self.put("team4", piece, x, y, WHITE);
            }
            for k in 0..beaten {
                self.put("team4", [66., 95., 92., 122.], 640. - 28. * k as f32, y, WHITE);
            }
            let members = g.picks.iter().skip(side).step_by(2).take(g.online.size);
            for (k, p) in members.enumerate() {
                let r = [60. + 122. * k as f32, y + 36., 80., 64.];
                self.face(p.id, r, if k < out { [90, 90, 94, 255] } else { WHITE });
                self.frame(r, 1.5, if k < out { [90, 90, 94, 255] } else { [220, 220, 226, 255] });
            }
        }
        self.info("[Start]  Goes on");
    }
    /// Among more than two: who is who, over their heads.
    fn names(&mut self, f: &Fight) {
        let c = &f.camera;
        let ahead = (c.target - c.eye).normalize_or(Vec3::NEG_Z);
        let right = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(ahead);
        // (the picture is `view`'s: a window narrower than 4:3 sees as much to the sides)
        let wide = (720. + 2. * self.side) * self.scale[0];
        let high = 480. * self.scale[1] + 2. * self.top;
        let zoom = high * 0.5 / (c.fov * 0.5 * (1.33 * high / wide).max(1.)).tan();
        for (i, p) in f.players.iter().enumerate().filter(|p| p.1.hp > 0) {
            let at = Vec3::new(p.pos.x, p.floor + p.height + 1.95, p.pos.y) - c.eye;
            let far = at.dot(ahead);
            if far > 0.5 {
                let at = Vec2::new(at.dot(right), -at.dot(up)) * zoom / far + Vec2::new(wide, high) * 0.5;
                let x = (at.x - self.left) / self.scale[0];
                let y = (at.y - self.top) / self.scale[1];
                let name = if f.com[i] { "COM".into() } else { format!("P{}", i + 1) };
                self.text([x, y.max(130.)], 0.5, 0.8, COLORS[i], &name);
            }
        }
    }
    fn clock(&mut self, f: &Fight) {
        let [x, y, w, h] = [322.5, 25., 75., 37.];
        self.image("game3", [0., 77., 75., 122.], [x, y, w, h], [255, 255, 255, 170]);
        self.image("game2", [0., 77., 75., 122.], [x, y, w, h], WHITE);
        let digit = |s: &mut Self, d: u16, x: f32| {
            let (u, v) = (36. * f32::from(d % 5), 36. * f32::from(d / 5));
            s.put("game0", [u, v, u + 36., v + 36.], x, 25., WHITE);
        };
        if f.mode == Mode::Practice || f.rules.time == 0 {
            self.put("game0", [0., 72., 52., 108.], 334., 25., WHITE);
        } else {
            let n = f.time.div_ceil(60);
            digit(self, n / 10 % 10, 332.);
            digit(self, n % 10, 352.);
        }
    }
    fn battle(&mut self, g: &Session) {
        let Some(f) = &g.game else { return };
        let at = self.rect([-self.side, 0., 720. + 2. * self.side, 480.]);
        self.out.push(Draw::Image { texture: CORNERS, at, from: [0., 0., 1., 1.], tint: WHITE });
        if f.mode == Mode::Demo {
            // the title goes over a fight that plays by itself
            return self.opening(g);
        }
        let posing = matches!(f.phase, Phase::Result(POSE..) | Phase::Replay(_) | Phase::Intro(..));
        if !posing {
            for i in 0..f.players.len() {
                self.life(f, i);
            }
            if f.players.len() > 2 {
                self.names(f);
            }
            self.clock(f);
            self.said(f);
        }
        if let Some(words) = &f.words {
            self.band(418., 30., [0, 0, 0, 110]);
            let wide: f32 = words.chars().filter_map(|c| LETTERS.iter().find(|l| l.0 == c)).map(|l| l.4 - 2.).sum();
            self.text([360., 433.], 0.5, (680. / wide.max(1.)).min(1.1), WHITE, words);
        }
        match f.phase {
            Phase::Intro(..) => {}
            // (it flickers on)
            Phase::Replay(0..6) => {}
            Phase::Replay(n @ 24..57) if (n / 6) % 2 == 0 => {}
            Phase::Replay(_) => self.word(400., 1., "REPLAY"),
            Phase::Ready(n) => self.word(236., 1., if n > 28 { "GET READY" } else { "FIGHT !!" }),
            Phase::Result(n) if n < 50 => {
                if f.over() {
                    self.word(236., 1., "TIME UP");
                } else if f.players.iter().all(|p| p.hp == 0) {
                    self.word(236., 1., "DOUBLE K.O.");
                } else {
                    for (p, x) in [([0., 0., 110., 90.], 236.), ([110., 0., 224., 90.], 358.)] {
                        self.put("game27", p, x, 190., WHITE);
                    }
                    for x in [338., 466.] {
                        self.put("game27", [0., 90., 36., 118.], x, 253., WHITE);
                    }
                }
            }
            Phase::Result(..=REPLAY) => {}
            // (after the winner's words)
            Phase::Result(n) if n > POSE + 300 && f.mode == Mode::Team && f.finished() => self.teams(g, f),
            Phase::Result(_) => {
                let alone = f.alone();
                self.word(
                    372.,
                    1.,
                    match f.best() {
                        None => "DRAW",
                        Some(1) if alone && f.finished() => "YOU LOSE",
                        _ => "WINNER",
                    },
                );
                if f.finished() && f.mode.ladder() && f.mode != Mode::Survival && f.champion() != Some(0) {
                    let ask = self.keys("CONTINUE ?     [Start]  Yes     [Back]  No");
                    self.text([360., 462.], 0.5, 1., WHITE, &ask);
                }
            }
            Phase::Play | Phase::Drop(..) => {}
        }
        if f.mode.ladder() && !posing {
            let grey = [205, 205, 208, 220];
            let what = if f.mode == Mode::Survival { "WINS" } else { "STAGE" };
            let n = g.bout + usize::from(f.mode != Mode::Survival);
            self.text([664., 420.], 1., 0.9, grey, &format!("{what} {n}"));
            if f.mode == Mode::Attack {
                self.text([664., 438.], 1., 0.9, grey, &time(g.clock));
            }
        }
        if f.paused {
            self.pause(f);
        }
        if g.online.stalled > 30 {
            self.text([360., 400.], 0.5, 1., WHITE, "WAITING FOR THE OTHERS");
        }
    }
    /// The last hit's word and the combo, at the side of who did it.
    fn said(&mut self, f: &Fight) {
        for (i, p) in f.players.iter().enumerate() {
            let x = |wide: f32| if i % 2 == 0 { 58. } else { 662. - wide };
            // (below the bars, one under the other)
            let down = match f.players.len() {
                2 if f.mode.bench() => 22.,
                2 => 0.,
                _ => 46. + 54. * (i / 2) as f32,
            };
            if p.combo > 1 {
                let n = usize::from(p.combo.min(99));
                let mut at = x(146.);
                for d in [n / 10, n % 10].into_iter().skip(usize::from(n < 10)) {
                    let (u, v) = (17. * (d % 7) as f32, if d < 7 { 0. } else { 21. });
                    self.put("game9", [u, v, u + 17., v + 21.], at, 84. + down, WHITE);
                    at += 17.;
                }
                self.put("game9", [51., 21., 82., 42.], at + 2., 84. + down, WHITE);
                self.put("game9", [0., 45., 80., 64.], at + 36., 87. + down, WHITE);
            }
            let Some((word, _, _)) = f.word.filter(|w| w.2 == i) else { continue };
            match word {
                "HOLD" => self.put("game12", [0., 49., 54., 64.], x(54.), 110. + down, WHITE),
                _ => {
                    // (HI is on the same line as COUNTER)
                    let from = if word == "COUNTER" { 20. } else { 0. };
                    let left = x(111. - from + 60.);
                    self.put("game11", [from, 33., 111., 48.], left, 110. + down, WHITE);
                    self.put("game11", [39., 49., 96., 64.], left + 111. - from + 4., 110. + down, WHITE);
                }
            }
        }
    }
    fn pause(&mut self, f: &Fight) {
        self.band(0., 480., [0, 0, 0, 120]);
        if f.list {
            self.text([360., 96.], 0.5, 1.1, WHITE, "COMMAND LIST");
            let rows = [
                ("[P]", "Punch"),
                ("[K]", "Kick"),
                ("[F]", "Free: guard"),
                ("[F] with a direction back", "Hold"),
                ("[T]", "Throw"),
                ("Ahead, ahead", "Dash"),
                ("Up or down, tapped", "Sidestep"),
                ("Up, held", "Jump"),
                ("[P] [K] [F] together", "Tag Battle: the partner"),
            ];
            for (i, (key, what)) in rows.into_iter().enumerate() {
                let y = 140. + 30. * i as f32;
                let key = self.keys(key);
                self.text([110., y], 0., 1., GREY, &key);
                self.text([430., y], 0., 1., WHITE, what);
            }
            return;
        }
        self.put("game19", [0., 0., 64., 12.], 324., 160., WHITE);
        self.put("game19", [0., 12., 10., 24.], 388., 160., WHITE);
        // (two of the lines go on in the picture's next row); and where each glow is
        const ROWS: [(&[Piece], Piece); PAUSE] = [
            (&[[0., 0., 94., 12.]], [0., 0., 104., 24.]),
            (&[[0., 12., 128., 24.], [0., 24., 10., 36.]], [104., 0., 256., 24.]),
            (&[[0., 36., 128., 48.], [0., 48., 51., 60.]], [0., 24., 192., 48.]),
            (&[[51., 48., 95., 60.]], [190., 24., 248., 48.]),
        ];
        for (i, (parts, light)) in ROWS.into_iter().enumerate() {
            let y = 204. + 30. * i as f32;
            let wide: f32 = parts.iter().map(|p| p[2] - p[0]).sum();
            let mut x = 360. - wide / 2.;
            let on = i == f.cursor;
            if on {
                let w = light[2] - light[0];
                self.put("game21", light, 360. - w / 2., y - 6., WHITE);
            }
            for p in parts {
                self.put("game22", *p, x, y, if on { WHITE } else { [190, 190, 194, 255] });
                x += p[2] - p[0];
            }
        }
    }
    fn gallery(&mut self, g: &Session) {
        let f = &self.data.fighters[g.picks[0].id];
        let motion = f.action(g.clip).0;
        let frames = f.length(motion);
        self.band(0., 58., [0, 0, 0, 190]);
        self.text([48., 24.], 0., 1.1, WHITE, &f.name);
        self.text([48., 45.], 0., 0.8, GREY, &format!("{} / {}     {frames} frames", g.clip + 1, f.actions.len()));
        self.info(if g.paused {
            "PAUSED     [P] [K]  Skip 10     [F]  Play     [Start]  Character"
        } else {
            "[P] [K]  Motion   [F]  Pause   [T]  Stage   [Start]  Character"
        });
        let done = (g.time % u32::from(frames)) as f32 / f32::from(frames);
        self.bar([0., 426., 720. * done, 3.], [104, 146, 208, 255]);
    }
    fn clear(&mut self, g: &Session) {
        self.band(0., 480., [0, 0, 0, 130]);
        let name = self.data.fighters[g.picks[0].id].name.to_uppercase();
        self.word(180., 1., &name);
        match g.mode() {
            Some(Mode::Survival) => self.word(250., 1., &format!("{} WINS", g.bout)),
            Some(Mode::Attack) => {
                self.word(250., 1., "FINISH");
                self.text([360., 310.], 0.5, 1.4, WHITE, &time(g.clock));
            }
            _ => self.word(250., 1., "STORY CLEAR"),
        }
        self.info("Returns to Mode Selection screen");
    }
}
/// How wide each fighter's name is on its picture.
const PLATES: [f32; 18] = [73., 66., 69., 46., 54., 92., 85., 72., 31., 101., 53., 114., 51., 79., 81., 78., 62., 70.];
/// Minutes, seconds and hundredths.
fn time(ticks: u32) -> String {
    format!("{:02}:{:02}:{:02}", ticks / 3600, ticks / 60 % 60, ticks % 60 * 100 / 60)
}

pub fn draw(data: &Catalog, g: &Session, [w, h]: [f32; 2]) -> Vec<Draw> {
    // (720 x 480 make a picture of 4:3)
    let tall = h.min(w * 0.75);
    let scale = [tall / 540., tall / 480.];
    let side = (w - scale[0] * 720.) / 2.;
    let touch = kumite_sdk::preferences().touch;
    let mut s = Screen { out: vec![], data, scale, left: side, top: (h - tall) / 2., side: side / scale[0], touch };
    match g.page {
        Page::Title => s.opening(g),
        Page::Menu => s.modes(g),
        Page::Options => s.options(g),
        Page::Party => s.party(g),
        Page::Select(side) => s.select(g, side),
        Page::Stage => s.stage(g),
        Page::Gallery => s.gallery(g),
        Page::Theater => s.theater(g),
        Page::Movie(..) => s.movie(g),
        Page::Battle => s.battle(g),
        Page::Clear => s.clear(g),
    }
    s.out
}
