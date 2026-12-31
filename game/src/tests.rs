use super::*;
use crate::{
    camera::{Camera, Shot},
    commands::{AHEAD, BACK, F, K, Now, P, Ring},
    fight::{Doing, LIFE, Phase},
};
use glam::Vec2;
use sdk::Call;
use std::{collections::HashMap, fs::File, io::BufReader};

fn key(k: Key) -> Input {
    Input { keys: vec![(0, k)], ..Default::default() }
}

#[test]
fn commands_are_matched_back_in_time() {
    let ring = |pads: &[(u8, usize)]| {
        let mut r = Ring::default();
        for &(p, n) in pads {
            (0..n).for_each(|_| r.push(p));
        }
        r
    };
    let ask = |code: &[u8], r: &Ring, now: Now| {
        let (ago, _) = r.press(12)?;
        commands::find(&[code.to_vec()], r, ago, &now, |_| true)
    };
    let idle = Now::default();
    // forward and punch; forward, forward and kick within 10 ticks
    let one = [2, P, 4, AHEAD, 0x22, 1, 0x3c];
    assert_eq!(ask(&one, &ring(&[(0, 9), (AHEAD, 3), (AHEAD | P, 2)]), idle), Some(0x13c));
    assert_eq!(ask(&one, &ring(&[(0, 9), (AHEAD, 3), (P, 2)]), idle), None);
    let two = [2, K, 0, 20, 2, AHEAD, 2, 0, 2, AHEAD, 0x22, 0, 7];
    let twice = [(0, 9), (AHEAD, 3), (0, 3), (AHEAD, 3), (AHEAD | K, 1)];
    assert_eq!(ask(&two, &ring(&twice), idle), Some(7));
    assert_eq!(ask(&two, &ring(&[(0, 9), (AHEAD, 30), (0, 3), (AHEAD, 25), (AHEAD | K, 1)]), idle), None);
    // free with back held a moment ago
    let hold = [2, F, 0, 16, 9, BACK, 0x22, 0, 0x74];
    assert_eq!(ask(&hold, &ring(&[(0, 9), (BACK, 5), (BACK | F, 2)]), idle), Some(0x74));
    // a string: the press came while the first attack ran
    let next = [0x13, 0, 0xfb, 2, P, 0, 0x64, 0x12, 0, 0xfb, 0x22, 1, 0xd];
    let r = ring(&[(0, 30), (P, 3), (0, 8), (P, 4), (0, 3)]);
    assert_eq!(ask(&next, &r, Now { action: 0xfb, frame: 16, ..idle }), Some(0x10d));
    assert_eq!(ask(&next, &r, Now { action: 0xfb, frame: 4, ..idle }), None);
    assert_eq!(ask(&next, &r, Now { action: 0xfc, frame: 16, ..idle }), None);
    // two buttons a tick apart are one press
    assert_eq!(ring(&[(0, 5), (F, 1), (F | P, 2)]).press(8), Some((1, F | P)));
}

/// Two at every arena's walls, along them and one behind the other: the camera finds a place that sees both.
fn close_to_walls(data: &Catalog) -> Result<()> {
    let (mut all, mut bad, mut least) = (0, vec![], f32::MAX);
    for arena in &data.arenas {
        let g = arena.ground()?;
        for i in 0..16 {
            let way = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 16.);
            let (mut p, mut stop) = (g.start, None);
            for _ in 0..400 {
                (p, stop) = g.keep(p, p + way * 0.1);
                if stop.is_some() {
                    break;
                }
            }
            let Some(stop) = stop else { continue };
            for line in [stop.out.perp(), -stop.out.perp(), stop.out, -stop.out] {
                let mut line = line;
                let at = [-0.5, 0.5].map(|x| g.keep(p, p + stop.out * 0.5 + line * x).0);
                let mut c = Camera::default();
                for _ in 0..240 {
                    let (at, mid) = (at.to_vec(), (at[0] + at[1]) * 0.5);
                    c.follow(
                        &Shot {
                            at,
                            mid,
                            line,
                            floor: arena.floor.high,
                            low: 0.,
                            top: 1.7,
                            turn: 0.,
                            zoom: 1.,
                            high: 0.,
                        },
                        Some(&g),
                    );
                    if c.swap() {
                        line = -line;
                    }
                }
                let eye = Vec2::new(c.eye.x, c.eye.z);
                let far = eye.distance((at[0] + at[1]) * 0.5);
                (all, least) = (all + 1, least.min(far));
                if far < 2.4 || at.iter().any(|p| g.free(*p, eye) < 1.) {
                    bad.push(format!("{} {i} {far:.1}", arena.id));
                }
            }
        }
    }
    eprintln!("{all} places at walls, the nearest camera {least:.2} m, {} bad: {bad:?}", bad.len());
    assert!(bad.len() * 50 < all, "{} of {all}", bad.len());
    Ok(())
}

/// Each fighter's head turns to the other when they stand, as far as it can, and is the motion's in an attack.
fn heads(data: &Catalog) {
    let all = &data.fighters;
    let mut eyes = vec![];
    for id in 0..all.len() {
        for (away, high) in [(0., 0.), (0.7, 0.), (0., 1.4)] {
            let mut f = Fight::new(Mode::Practice, &[id, 0], Rules::default());
            let mut last = 0.;
            for n in 0..90 {
                f.players[1].height = high;
                if n == 45 {
                    f.players[1].pos.y = away;
                }
                f.tick(all, &Input::default());
                let (turn, neck) = f.players[0].seen(all)[1];
                let to = f.players[1].bones(all)[1].1 - neck;
                last = (turn * glam::Vec3::Z).angle_between(to).to_degrees();
            }
            // (Brad Wong, drunk, does not get there: still nearer than his motion does)
            let to = f.players[1].bones(all)[1].1 - f.players[0].seen(all)[1].1;
            let plain = (f.players[0].bones(all)[1].0 * glam::Vec3::Z).angle_between(to).to_degrees();
            assert!(last < 40. || last < plain, "{} looks {last} degrees past the other", all[id].name);
            for (turn, at) in &f.players[0].seen(all)[15..] {
                let to = f.players[1].bones(all)[1].1 + glam::Vec3::Y * 0.1 - *at;
                let eye = (*turn * glam::Vec3::Z).angle_between(to).to_degrees();
                assert!(eye < last.max(6.), "{}: an eye {eye}, the head {last}", all[id].name);
                eyes.push(eye as i32);
            }
        }
        let mut f = Fight::new(Mode::Practice, &[id, 0], Rules::default());
        for n in 0..60 {
            f.tick(all, &Input { pads: [u16::from(n > 40), 0, 0, 0], ..Default::default() });
        }
        let p = &f.players[0];
        assert!(p.doing != Doing::Attack || p.seen(all)[1].0.angle_between(p.bones(all)[1].0) < 0.01);
    }
    eprintln!("eyes are off by {eyes:?} degrees");
}

/// Four fight to the end, two against two and all against all, also over the edges; and two computers that get the same
/// pads have the same match.
fn four(data: &Catalog) -> Result<()> {
    let all = &data.fighters;
    let (mut drops, mut ticks) = (0, 0);
    for seed in 0..12 {
        let mode = if seed % 2 == 0 { Mode::Teams } else { Mode::Free };
        let ids = [0, 1, 2, 3].map(|i| (seed * 5 + i * 4) % all.len());
        let mut both = [0, 1].map(|_| Fight::new(mode, &ids, Rules::default()));
        let mut arena = &data.arenas[[0, 1, 2, 11, 21, 5][seed % 6]];
        for f in &mut both {
            f.stand(arena.ground()?);
            f.com[0] = seed > 1;
        }
        for tick in 0.. {
            assert!(tick < 60_000, "{seed} never ends");
            let pad = [button::RIGHT, 1, 0, 2][tick / 9 % 4];
            let input = Input { pads: [pad, 0, 0, 0], ..Default::default() };
            let [a, b] = both.each_mut().map(|f| f.tick(all, &input));
            assert_eq!((&a, both[0].hash()), (&b, both[1].hash()), "{seed} at {tick}");
            let f = &both[0];
            for (i, p) in f.players.iter().enumerate() {
                assert!(p.pos.is_finite() && f.camera.eye.is_finite() && p.seen(all)[1].0.is_finite());
                assert!(f.players[p.foe].team != p.team, "{i} is after a friend");
                let up = matches!(p.doing, Doing::Free | Doing::Attack | Doing::Win);
                assert!(p.hp > 0 || !up || f.left() < 2, "{i} fights on beaten: {:?}", p.doing);
            }
            ticks += 1;
            if a == Event::Drop {
                let falls = arena.falls.as_ref().context("nothing below")?;
                arena = data.arenas.iter().find(|a| a.id == falls.to[0]).context("no arena")?;
                for f in &mut both {
                    f.land(all, arena.ground()?, falls.damage);
                }
                drops += 1;
            }
            if both[0].finished() && matches!(both[0].phase, Phase::Result(100..)) {
                break;
            }
        }
        let won = both[0].winner();
        assert!(both[0].players.iter().all(|p| (p.doing == Doing::Win) <= (Some(p.team) == won)));
    }
    eprintln!("fights of four: {ticks} ticks, {drops} drops");
    Ok(())
}

/// The rest needs a real pak: every arena and costume, and matches of all.
#[test]
fn a_real_pak() -> Result<()> {
    let Some(path) = std::env::var_os("OK_DOA3_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    let (mut meshes, mut materials) = (HashMap::new(), std::collections::HashSet::new());
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        // (as strict as the engine)
        Call::Material { id, size: [0, _], .. } => materials.remove(&id).then(Vec::new).or(Some(vec![])),
        Call::Mesh { id, indices: [], .. } => {
            meshes.remove(&id);
            Some(vec![])
        }
        Call::Material { id, size, rgba, .. } => {
            materials.insert(id);
            (rgba.len() == (size[0] * size[1] * 4) as usize).then(Vec::new)
        }
        Call::Mesh { id, material, moves, vertices, indices, .. } => {
            assert!(indices.len().is_multiple_of(12), "{id:x}: {} indices", indices.len());
            meshes.insert(id, moves.then_some(vertices.len()));
            materials.contains(&material).then(Vec::new)
        }
        Call::MeshMove { id, vertices } => {
            assert!(vertices.as_chunks::<4>().0.iter().all(|v| f32::from_le_bytes(*v).is_finite()));
            (meshes.get(&id) == Some(&Some(vertices.len()))).then(Vec::new)
        }
        Call::SoundFile(sdk::SoundFile { path, .. }) => {
            assert!(pak.size(path).is_some());
            Some(vec![])
        }
        Call::Exit(e) | Call::Log(e) => panic!("{e}"),
        _ => Some(vec![]),
    });
    let mut app = Player::open()?;
    crate::view::left_out(&mut app)?;
    let quick = std::env::var_os("OK_DOA3_QUICK").is_some();
    if !quick {
        app.session.go(Page::Battle);
        for i in 0..app.data.arenas.len() {
            app.session.arena = i;
            app.session.time = 37;
            let meshes = app.view.draw(&app.data, &app.session, 1.7)?.meshes.len();
            assert!(meshes > 0, "arena {i}");
            let start = std::time::Instant::now();
            for t in 0..30 {
                app.session.time = 40 + t;
                app.view.draw(&app.data, &app.session, 1.7)?;
            }
            let each = start.elapsed().as_secs_f32() * 1000. / 30.;
            eprintln!("{}: {meshes} meshes, {each:.2} ms", app.data.arenas[i].name);
        }
    }
    close_to_walls(&app.data)?;
    heads(&app.data);
    four(&app.data)?;
    let count = app.data.fighters.len();
    let mut seen: HashMap<Doing, usize> = HashMap::new();
    let (mut hits, mut drops, mut slams, mut silent) = (0, 0, 0, 0);
    let mut moves = std::collections::HashSet::new();
    let (mut words, mut ticks) = (HashMap::new(), 0u32);
    for id in 0..count {
        if !quick {
            for costume in 0..app.data.fighters[id].costumes.len() {
                app.session.picks[0] = Pick { id, costume };
                app.session.go(Page::Gallery);
                app.view.draw(&app.data, &app.session, 1.7)?;
            }
        }
        let all = &app.data.fighters;
        let mut f = Fight::new(Mode::Demo, &[id, (id + 1) % count], Rules::default());
        let mut arena = &app.data.arenas[id % app.data.arenas.len()];
        f.stand(arena.ground()?);
        for tick in 0..60_000 {
            assert!(tick < 50_000, "{id} never ends");
            let from = f.players.iter().map(|p| p.pos).collect::<Vec<_>>();
            let event = f.tick(all, &Input::default());
            let ground = f.ground.clone().context("no ground")?;
            let inside = !matches!(f.phase, Phase::Ready(_) | Phase::Drop(..));
            for (p, from) in f.players.iter().zip(from).filter(|_| inside) {
                assert_eq!(ground.free(from, p.pos), 1., "{id} goes through a wall at {}", p.pos);
            }
            assert!(f.camera.eye.is_finite() && f.camera.target.is_finite());
            // (some actions have none on the disc)
            for p in &f.players {
                assert!(p.from(all).has(p.motion), "{} {:x}: no motion {:x}", all[p.fighter].name, p.action, p.motion);
            }
            match event {
                Event::Drop => {
                    let falls = arena.falls.as_ref().context("nothing below")?;
                    arena = app.data.arenas.iter().find(|a| a.id == falls.to[0]).context("no arena")?;
                    f.land(all, arena.ground()?, falls.damage);
                    drops += 1;
                }
                Event::Leave => break,
                Event::Hit(j) => {
                    hits += 1;
                    // a blow is heard in the tick it lands (a throw has its own times)
                    let struck = matches!(f.players[j].doing, Doing::Hit | Doing::Fall);
                    silent += usize::from(struck && !f.cues.iter().any(|c| matches!(c, Cue::Common(_))));
                }
                _ => {}
            }
            ticks += 1;
            slams += f.cues.iter().filter(|c| **c == Cue::Common(7)).count();
            if let Some((w, 60, _)) = f.word {
                *words.entry(w).or_insert(0) += 1;
            }
            for p in &f.players {
                assert!((-90. ..9.1).contains(&p.height), "{id} {}", p.height);
                let bones = p.seen(all);
                assert!(bones.iter().all(|b| b.1.is_finite() && b.0.is_finite()));
                *seen.entry(p.doing).or_default() += 1;
                moves.insert((p.fighter, p.motion));
            }
        }
        assert!(f.finished());
    }
    eprintln!("{ticks} ticks, {hits} hits, {slams} slams, {drops} drops, {} different motions, {words:?}", moves.len());
    eprintln!("{seen:?}");
    assert_eq!(silent, 0, "blows without a sound");
    for f in &app.data.fighters {
        assert!(f.grab().is_some(), "{} has no plain throw", f.name);
    }
    for doing in [Doing::Attack, Doing::Throw, Doing::Thrown, Doing::Blocked, Doing::Fall, Doing::Rise, Doing::Win] {
        assert!(seen.contains_key(&doing), "no {doing:?}");
    }
    // each hold catches its kinds of attack: high, middle, low (Genra, the last, has none on the disc)
    let all = &app.data.fighters;
    for id in 0..all.len() - 1 {
        for (way, kinds) in [(button::UP, [0, 1]), (0, [2, 3]), (button::DOWN, [4, 5])] {
            let mut f = Fight::new(Mode::Practice, &[id, 0], Rules::default());
            for n in 0..140 {
                let pad = if n > 130 { button::LEFT | way | 4 } else { 0 };
                f.tick(all, &Input { pads: [pad, 0, 0, 0], ..Default::default() });
            }
            let a = f.players[0].action;
            assert!(
                kinds.iter().any(|&k| fight::caught(&all[id], a, k).is_some()),
                "{id}: no hold with {way:x}: {a:x}"
            );
        }
    }
    // up steps away from the camera and down towards it, on either side
    for id in 0..all.len() {
        for side in [1., -1.] {
            for (pad, away) in [(button::UP, true), (button::DOWN, false)] {
                let mut f = Fight::new(Mode::Practice, &[id, 0], Rules::default());
                for n in 0..60 {
                    if n == 20 {
                        f.players.iter_mut().for_each(|p| (p.pos.x, p.face) = (p.pos.x * side, p.face * side));
                    }
                    let from = f.camera.eye.z;
                    let pad = if (40..43).contains(&n) { pad } else { 0 };
                    f.tick(all, &Input { pads: [pad, 0, 0, 0], ..Default::default() });
                    assert!(n < 1 || from > 1., "{from}");
                }
                let z = f.players[0].pos.y;
                assert!(z.abs() > 0.1 && (z < 0.) == away, "{id} on {side}: {pad:x} goes to {z}");
            }
        }
    }
    // a jump leaves the floor at its 8th frame, is 28 ticks in the air and comes down as far away as on the disc
    for (pad, far) in [(0, 0.), (button::RIGHT, 1.35), (button::LEFT, -1.3)] {
        let mut f = Fight::new(Mode::Practice, &[0, 0], Rules::default());
        f.players[1].pos.x = f.players[0].pos.x + 3.;
        let (mut from, mut air) = (f.players[0].pos.x, 0);
        for n in 0..90 {
            let pads = [if (30..38).contains(&n) { button::UP | pad } else { 0 }, 0, 0, 0];
            f.tick(all, &Input { pads, ..Default::default() });
            if f.players[0].doing != Doing::Jump && air == 0 {
                from = f.players[0].pos.x;
            }
            air += i32::from(f.players[0].height > 0.);
        }
        let gone = f.players[0].pos.x - from;
        assert!((26..=28).contains(&air) && (gone - far).abs() < 0.1, "{pad:x}: {air} ticks, {gone} m");
    }
    // practice heals, and losing the focus stops the game
    let all = &app.data.fighters;
    let mut f = Fight::new(Mode::Practice, &[0, 0], Rules::default());
    let press = |f: &mut Fight, n: u32, pad: u16| {
        for _ in 0..n {
            f.tick(all, &Input { pads: [pad, 0, 0, 0], ..Default::default() });
            if std::env::var_os("OK_DOA3_TRACE").is_some() {
                let (a, b) = (&f.players[0], &f.players[1]);
                eprintln!(
                    "{pad:x} {:?} {:x} {} {:.2?} | {:?} {:.2?} {}",
                    a.doing, a.action, a.frame, a.pos, b.doing, b.pos, b.hp
                );
            }
        }
    };
    press(&mut f, 45, button::RIGHT);
    press(&mut f, 30, 1);
    assert!(f.players[1].hp < LIFE, "the first punch misses: {:?}", f.players[0].pos);
    f.tick(all, &Input { blurred: true, ..Default::default() });
    let ticks = f.ticks;
    press(&mut f, 9, 0);
    assert_eq!(f.ticks, ticks);
    // (the pause's first line goes on)
    f.tick(all, &key(Key::Start));
    press(&mut f, 160, 0);
    assert_eq!(f.players[1].hp, LIFE);
    // the menus lead to every mode, and each ladder ends
    let press = |app: &mut Player, keys: &[Key]| -> Result<()> {
        for &k in keys {
            app.session.tick(&app.data, &key(k));
            app.draw([1280., 720.])?;
        }
        Ok(())
    };
    app.session = Session::default();
    app.session.go(Page::Title);
    for (i, (mode, _)) in MENU.iter().enumerate() {
        press(&mut app, &[Key::Start])?;
        assert_eq!((app.session.page, app.session.cursor), (Page::Menu, i));
        press(&mut app, &[Key::Start])?;
        match mode {
            None if i == OPTIONS => {
                assert_eq!(app.session.page, Page::Options);
                press(&mut app, &[Key::Down, Key::Right, Key::Back])?;
            }
            None => assert_eq!(app.session.page, Page::Menu, "a locked mode opens"),
            Some(mode) => {
                if *mode == Mode::Versus {
                    assert_eq!(app.session.page, Page::Party);
                    press(&mut app, &[Key::Start])?;
                }
                assert_eq!(app.session.page, Page::Select(0));
                press(&mut app, &[Key::Start])?;
                if !mode.ladder() {
                    press(&mut app, &[Key::Right, Key::Start, Key::Right, Key::Down, Key::Start])?;
                }
                let want = if *mode == Mode::Versus { Mode::Solo } else { *mode };
                for bout in 0..if mode.ladder() { LADDER } else { 0 } {
                    assert!(app.session.picks[1].id != app.session.picks[0].id, "{bout}");
                    let f = app.session.game.as_mut().context("no fight")?;
                    assert_eq!(f.mode, want);
                    f.phase = Phase::Result(60);
                    (f.wins, f.players[1].hp) = ([2, 0, 0, 0], 0);
                    f.players[0].hp = 100;
                    press(&mut app, &[Key::Start])?;
                }
                if *mode == Mode::Survival {
                    // one life for all, and it goes on until that is gone
                    let f = app.session.game.as_mut().context("no fight")?;
                    assert_eq!(f.players[0].hp, 100 + LIFE / 5);
                    f.phase = Phase::Result(60);
                    (f.wins, f.players[0].hp) = ([0, 1, 0, 0], 0);
                    press(&mut app, &[Key::Start])?;
                    assert_eq!(app.session.bout, LADDER);
                }
                if mode.ladder() {
                    assert_eq!(app.session.page, Page::Clear);
                    press(&mut app, &[Key::Start])?;
                    assert_eq!(app.session.page, Page::Clear, "gone before it was read");
                    app.session.time = 60;
                    press(&mut app, &[Key::Start])?;
                } else {
                    let f = app.session.game.as_ref().context("no fight")?;
                    assert_eq!(f.mode, want);
                    // pause, up to its last line, and out
                    press(&mut app, &[Key::Start, Key::Down, Key::Start, Key::Start, Key::Up, Key::Up, Key::Start])?;
                }
            }
        }
        assert_eq!(app.session.page, Page::Menu, "{i}");
        press(&mut app, &[Key::Right, Key::Back])?;
    }
    assert_eq!(app.session.options[1], 2);
    let all: usize = (0..STAGES.len()).map(|i| app.data.parts(i).len()).sum();
    assert_eq!(all, app.data.arenas.len(), "an arena is in two stages or in none");
    Ok(())
}

/// A drawn round counts for both, so that a match of nothing but draws ends; the rounds say who won it.
#[test]
fn draws_end() {
    let mut f = Fight::new(Mode::Versus, &[0, 1], Rules::default());
    f.rules.rounds = 2;
    f.players.iter_mut().for_each(|p| p.hp = 0);
    f.score();
    assert_eq!((f.wins, f.finished(), f.champion()), ([1, 1, 0, 0], false, None));
    f.score();
    assert_eq!((f.wins, f.finished(), f.best()), ([2, 2, 0, 0], true, None));
    // one round ahead, then a draw: theirs is the match
    f.wins = [1, 0, 0, 0];
    f.score();
    assert_eq!((f.finished(), f.winner(), f.best()), (true, None, Some(0)));
}
