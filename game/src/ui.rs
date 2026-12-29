//! The fight's bars and the menus, in a 1280 x 720 area in the middle.
use crate::{
    COLUMNS, Catalog, MENU, Page, Session,
    fight::{CLOCK, LIFE, Mode, Phase},
};
use kumite_sdk::{Align, Draw, Row};

type Color = [u8; 4];
const WHITE: Color = [255; 4];
const GOLD: Color = [255, 193, 69, 255];
const GREY: Color = [187, 191, 206, 255];
const INK: Color = [10, 11, 18, 225];
const RED: Color = [209, 40, 32, 255];
const BLUE: Color = [29, 114, 212, 255];
/// The pack's pictures that the menus use: three sheets of six faces, 3 x 2.
pub const PICTURES: [(u32, &str); 3] = [(1, "faces0"), (2, "faces1"), (3, "faces2")];

struct Screen {
    out: Vec<Draw>,
    scale: f32,
    left: f32,
    top: f32,
}
impl Screen {
    fn xy(&self, x: f32, y: f32) -> [f32; 2] {
        [self.left + x * self.scale, self.top + y * self.scale]
    }
    fn rect(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [x, y] = self.xy(x, y);
        [x, y, w * self.scale, h * self.scale]
    }
    fn bar(&mut self, r: [f32; 4], color: Color) {
        self.out.push(Draw::Rect { at: self.rect(r), round: 0., color });
    }
    fn slash(&mut self, [x, y, w, h]: [f32; 4], bias: f32, color: Color) {
        let corners = vec![self.xy(x + bias, y), self.xy(x + w + bias, y), self.xy(x + w, y + h), self.xy(x, y + h)];
        self.out.push(Draw::Polygon { corners, color });
    }
    fn image(&mut self, i: u32, r: [f32; 4], from: [f32; 4], tint: Color) {
        self.out.push(Draw::Image { texture: i, at: self.rect(r), from, tint });
    }
    fn label(&mut self, x: f32, y: f32, size: f32, align: Align, color: Color, text: impl Into<String>) {
        self.out.push(Draw::Text {
            text: text.into(),
            at: self.xy(x, y),
            size: size * self.scale,
            align,
            row: Row::Middle,
            mono: false,
            color,
        });
    }
    fn center(&mut self, y: f32, size: f32, color: Color, text: impl Into<String>) {
        self.label(640., y, size, Align::Center, color, text);
    }
    fn footer(&mut self, text: &str) {
        self.bar([0., 662., 1280., 58.], INK);
        self.bar([0., 662., 1280., 1.], [255, 255, 255, 60]);
        self.center(690., 20., WHITE, text);
    }
    fn menu(&mut self, g: &Session) {
        self.bar([0., 0., 1280., 720.], [4, 5, 14, 120]);
        self.label(70., 300., 92., Align::Left, WHITE, "DEAD OR ALIVE 3");
        self.bar([74., 362., 560., 5.], RED);
        self.slash([840., 0., 460., 662.], 0., INK);
        self.bar([840., 0., 4., 662.], RED);
        self.label(920., 100., 18., Align::Left, GOLD, "OPENKUMITE    /    ALPHA");
        self.label(920., 153., 40., Align::Left, WHITE, "GAME MODE");
        for (i, name) in MENU.iter().enumerate() {
            let active = i == g.cursor;
            let y = 225. + 67. * i as f32;
            let color = if active { WHITE } else { GREY };
            if active {
                self.slash([895., y - 28., 385., 56.], 13., RED);
                self.slash([888., y - 28., 5., 56.], 13., GOLD);
            }
            self.label(925., y, 17., Align::Left, color, format!("0{}", i + 1));
            self.label(970., y, 26., Align::Left, color, *name);
        }
        self.label(920., 591., 19., Align::Left, GOLD, "ENTER    Select mode");
        self.footer("Arrows    Change mode          /          K    Quick fight          /          J    Watch demo");
    }
    fn select(&mut self, data: &Catalog, g: &Session, side: usize) {
        let who = g.picks[side];
        let color = if side == 0 { RED } else { BLUE };
        self.slash([-48., 25., 665., 54.], 16., color);
        self.label(60., 52., 28., Align::Left, WHITE, format!("{}    /    CHOOSE P{}", MENU[g.cursor], side + 1));
        for i in 0..data.fighters.len() {
            let (column, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
            let r = [60. + column * 176., 96. + row * 92., 168., 86.];
            let selected = i == who.id;
            // (80 x 48 of 256 x 128 each)
            let from = [column * 0.3125, (row % 2.) * 0.375, 0.3125, 0.375];
            let sheet = 1 + (i / 6) as u32;
            self.image(sheet, r, from, if selected { WHITE } else { [150, 155, 170, 255] });
            if selected {
                self.out.push(Draw::Frame { at: self.rect(r), width: 4. * self.scale, color: GOLD, round: 0. });
            }
        }
        let f = &data.fighters[who.id];
        self.slash([681., 545., 662., 102.], 27., INK);
        self.slash([681., 545., 7., 102.], 27., color);
        self.label(736., 579., 34., Align::Left, WHITE, f.name.to_uppercase());
        self.label(728., 622., 19., Align::Left, GOLD, format!("COSTUME   {} / {}", who.costume + 1, f.costumes.len()));
        self.footer("Arrows    Fighter          /          U  I    Costume          /          Enter    Confirm          /          Esc    Back");
    }
    fn battle(&mut self, data: &Catalog, g: &Session) {
        let Some(f) = &g.game else { return };
        for (i, p) in f.players.iter().enumerate() {
            let x = if i == 0 { 55. } else { 709. };
            let align = if i == 0 { Align::Left } else { Align::Right };
            let left = if i == 0 { x + 22. } else { x + 498. };
            self.slash([x - 8., 22., 532., 76.], 18., INK);
            self.label(left, 44., 23., align, WHITE, data.fighters[p.fighter].name.to_uppercase());
            self.bar([x, 66., 516., 20.], [68, 43, 48, 255]);
            let w = f32::from(p.hp) / f32::from(LIFE) * 516.;
            let start = if i == 0 { x + 516. - w } else { x };
            self.bar([start, 66., w, 20.], if p.hp * 4 < LIFE { RED } else { GOLD });
            self.bar([start, 66., w, 5.], [255, 255, 255, 100]);
            for k in 0..2 {
                let x = if i == 0 { x + 454. + k as f32 * 25. } else { x + 10. + k as f32 * 25. };
                self.slash([x, 38., 16., 12.], 4., if f.wins[i] > k { GOLD } else { [72, 72, 85, 255] });
            }
            if p.combo > 1 {
                self.label(left, 140., 28., align, GOLD, format!("{} HITS", p.combo));
            }
        }
        if let Some((word, _)) = f.word {
            self.center(150., 30., GOLD, word);
        }
        self.bar([588., 20., 104., 82.], INK);
        let timer =
            if f.mode == Mode::Practice { "--".into() } else { format!("{:02}", f.time.min(CLOCK).div_ceil(60)) };
        self.center(60., 52., WHITE, timer);
        let message = if f.paused {
            Some("PAUSED".into())
        } else {
            match f.phase {
                Phase::Ready(n) => Some(if n > 28 { format!("ROUND {}", f.round) } else { "FIGHT".into() }),
                Phase::Result(n) if n < 50 => Some(if f.time == 0 { "TIME OVER".into() } else { "K.O.".into() }),
                Phase::Result(_) => Some(f.winner().map_or_else(
                    || "DRAW".to_string(),
                    |i| format!("{} WINS", data.fighters[f.players[i].fighter].name.to_uppercase()),
                )),
                Phase::Play => None,
            }
        };
        if let Some(title) = message {
            self.slash([260., 196., 740., 91.], 24., INK);
            self.center(240., 44., GOLD, title);
        }
        if f.paused {
            self.footer("Enter    Resume          /          J    Restart          /          Esc    Main menu");
        } else if f.finished() && matches!(f.phase, Phase::Result(45..)) {
            self.footer("Enter    Continue          /          Esc    Main menu");
        } else if f.mode == Mode::Demo {
            self.footer("DEMO          /          Enter    Take control          /          Esc    Main menu");
        } else if f.mode == Mode::Practice {
            self.footer("U  Punch     /     I  Kick     /     J  Guard     /     J + direction  Hold     /     K  Throw     /     Up, down tapped  Sidestep");
        } else if f.mode == Mode::Arcade {
            self.center(688., 19., WHITE, format!("FIGHT   {} / {}", g.bout + 1, crate::LADDER));
        }
    }
}

pub fn draw(data: &Catalog, g: &Session, [w, h]: [f32; 2]) -> Vec<Draw> {
    let scale = (w / 1280.).min(h / 720.);
    let mut s = Screen { out: vec![], scale, left: (w - scale * 1280.) * 0.5, top: (h - scale * 720.) * 0.5 };
    match g.page {
        Page::Menu => s.menu(g),
        Page::Select(side) => s.select(data, g, side),
        Page::Stage => {
            s.slash([290., 34., 700., 80.], 18., INK);
            s.center(75., 32., WHITE, format!("<    {}    >", data.arenas[g.arena].name.to_uppercase()));
            s.footer("Arrows    Arena          /          Enter    Fight          /          Esc    Back");
        }
        Page::Gallery => {
            let f = &data.fighters[g.picks[0].id];
            let motion = f.action(g.clip).0;
            let frames = f.length(motion);
            s.slash([-40., 30., 454., 114.], 24., INK);
            s.label(34., 66., 26., Align::Left, WHITE, &f.name);
            s.label(
                34.,
                108.,
                19.,
                Align::Left,
                GOLD,
                format!("motion {motion:04x}     {frames} frames     {} / {}", g.clip + 1, f.actions.len()),
            );
            s.bar([0., 656., 1280., 6.], INK);
            let length = u32::from(frames);
            s.bar([0., 656., 1280. * (g.time % length) as f32 / length as f32, 6.], GOLD);
            if g.paused {
                s.footer("PAUSED       /       U  I    Skip 10 motions       /       J    Play       /       K    Arena       /       Enter    Back");
            } else {
                s.footer("Arrows    Camera       /       U  I    Motion       /       J    Pause       /       K    Arena       /       Enter    Back");
            }
        }
        Page::Battle => s.battle(data, g),
        Page::Clear => {
            s.bar([0., 0., 1280., 720.], [4, 5, 14, 150]);
            s.center(282., 40., GOLD, "ARCADE CLEAR");
            s.center(402., 63., WHITE, data.fighters[g.picks[0].id].name.to_uppercase());
            s.footer("Enter    Return to main menu");
        }
    }
    s.out
}
