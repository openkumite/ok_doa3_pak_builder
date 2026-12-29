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

#[test]
fn every_fighter_has_a_song() {
    assert_eq!(SONGS.iter().collect::<std::collections::HashSet<_>>().len(), SONGS.len());
}

/// The rest needs a real pak: every arena and costume, and matches of all.
#[test]
fn a_real_pak() -> Result<()> {
    let Some(path) = std::env::var_os("OK_DOA3_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
        Call::MeshMove { vertices, .. } | Call::Mesh { vertices, .. } => {
            assert!(vertices.as_chunks::<4>().0.iter().all(|v| f32::from_le_bytes(*v).is_finite()));
            Some(vec![])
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
        app.session.go(Page::Stage);
        for i in 0..app.data.arenas.len() {
            app.session.arena = i;
            app.session.time = 37;
            let meshes = app.view.draw(&app.data, &app.session, 1.7)?.meshes.len();
            assert!(meshes > 0, "arena {i}");
            eprintln!("{}: {meshes} meshes", app.data.arenas[i].name);
        }
    }
    let count = app.data.fighters.len();
    let mut seen: HashMap<Doing, usize> = HashMap::new();
    let (mut hits, mut moves) = (0, std::collections::HashSet::new());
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
        let mut f = Fight::new(Mode::Demo, [id, (id + 1) % count]);
        let arena = &app.data.arenas[id % app.data.arenas.len()].floor;
        let ground = std::rc::Rc::new(ground::Ground::load(arena)?);
        f.stand(ground.clone());
        for tick in 0..60_000 {
            assert!(tick < 50_000, "{id} never ends");
            let from = [0, 1].map(|i| f.players[i].pos);
            let event = f.tick(all, &Input::default());
            for (p, from) in f.players.iter().zip(from).filter(|_| !matches!(f.phase, Phase::Ready(_))) {
                assert_eq!(ground.free(from, p.pos), 1., "{id} goes through a wall at {}", p.pos);
            }
            match event {
                Event::Leave => break,
                Event::Hit(_) => hits += 1,
                _ => {}
            }
            ticks += 1;
            if let Some((w, 60)) = f.word {
                *words.entry(w).or_insert(0) += 1;
            }
            for p in &f.players {
                assert!((0. ..3.).contains(&p.height), "{id} {}", p.height);
                let bones = p.seen(all);
                assert!(bones.iter().all(|b| b.1.is_finite() && b.0.is_finite()));
                *seen.entry(p.doing).or_default() += 1;
                moves.insert((p.fighter, p.motion));
            }
        }
        assert!(f.finished());
    }
    eprintln!("{ticks} ticks, {hits} hits, {} different motions, {words:?}", moves.len());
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
            let mut f = Fight::new(Mode::Practice, [id, 0]);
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
    let mut f = Fight::new(Mode::Practice, [0, 0]);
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
    f.tick(all, &key(Key::Start));
    press(&mut f, 160, 0);
    assert_eq!(f.players[1].hp, LIFE);
    // the ladder ends
    app.session.picks[0] = Pick::default();
    app.session.bout = 0;
    app.session.start(&app.data, Mode::Arcade);
    for _ in 0..LADDER {
        assert!(app.session.picks[1].id != 0);
        let f = app.session.game.as_mut().context("no fight")?;
        f.phase = Phase::Result(60);
        f.wins = [2, 0];
        app.session.tick(&app.data, &key(Key::Start));
    }
    assert_eq!(app.session.page, Page::Clear);
    Ok(())
}
