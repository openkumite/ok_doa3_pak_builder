use super::*;
use crate::{
    commands::{AHEAD, BACK, F, K, Now, P, Ring},
    fight::{Doing, LIFE, Phase},
};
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
        commands::find(&[code.to_vec()], r, ago, &now)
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
    let count = app.data.fighters.len();
    let mut seen: HashMap<Doing, usize> = HashMap::new();
    let (mut hits, mut drops, mut slams) = (0, 0, 0);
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
        for (i, a) in all[id].actions.iter().enumerate() {
            assert!(a.2 > 16 || a.2 == 0 || a.2 == 13 || all[id].has(a.0), "{} {i:x} has no motion", all[id].name);
        }
        let mut f = Fight::new(Mode::Demo, [id, (id + 1) % count], Rules::default());
        let mut arena = &app.data.arenas[id % app.data.arenas.len()];
        f.stand(arena.ground()?);
        for tick in 0..60_000 {
            assert!(tick < 50_000, "{id} never ends");
            let from = [0, 1].map(|i| f.players[i].pos);
            let event = f.tick(all, &Input::default());
            let ground = f.ground.clone().context("no ground")?;
            let inside = !matches!(f.phase, Phase::Ready(_) | Phase::Drop(..));
            for (p, from) in f.players.iter().zip(from).filter(|_| inside) {
                assert_eq!(ground.free(from, p.pos), 1., "{id} goes through a wall at {}", p.pos);
            }
            assert!(f.camera.eye.is_finite() && f.camera.target.is_finite());
            match event {
                Event::Drop => {
                    let falls = arena.falls.as_ref().context("nothing below")?;
                    arena = app.data.arenas.iter().find(|a| a.id == falls.to[0]).context("no arena")?;
                    f.land(all, arena.ground()?, falls.damage);
                    drops += 1;
                }
                Event::Leave => break,
                Event::Hit(_) => hits += 1,
                _ => {}
            }
            ticks += 1;
            slams += f.cues.iter().filter(|c| **c == Cue::Common(5)).count();
            if let Some((w, 60, _)) = f.word {
                *words.entry(w).or_insert(0) += 1;
            }
            for p in &f.players {
                assert!((-9. ..4.5).contains(&p.height), "{id} {}", p.height);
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
            let mut f = Fight::new(Mode::Practice, [id, 0], Rules::default());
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
    // practice heals, and losing the focus stops the game
    let all = &app.data.fighters;
    let mut f = Fight::new(Mode::Practice, [0, 0], Rules::default());
    let press = |f: &mut Fight, n: u32, pad: u16| {
        for _ in 0..n {
            f.tick(all, &Input { pads: [pad, 0, 0, 0], ..Default::default() });
            if std::env::var_os("OK_DOA3_TRACE").is_some() {
                let [a, b] = &f.players;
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
                    (f.wins, f.players[1].hp) = ([2, 0], 0);
                    f.players[0].hp = 100;
                    press(&mut app, &[Key::Start])?;
                }
                if *mode == Mode::Survival {
                    // one life for all, and it goes on until that is gone
                    let f = app.session.game.as_mut().context("no fight")?;
                    assert_eq!(f.players[0].hp, 100 + LIFE / 5);
                    f.phase = Phase::Result(60);
                    (f.wins, f.players[0].hp) = ([0, 1], 0);
                    press(&mut app, &[Key::Start])?;
                    assert_eq!(app.session.bout, LADDER);
                }
                if mode.ladder() {
                    assert_eq!(app.session.page, Page::Clear);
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
