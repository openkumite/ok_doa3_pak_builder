use super::*;
use crate::{
    camera::{Camera, Shot},
    commands::{AHEAD, BACK, F, K, Now, P, Ring},
    data::{Bones, react},
    fight::{Doing, LIFE, Phase, mirrored},
};
use glam::{EulerRot, Quat, Vec2, Vec3};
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

#[test]
fn a_face_goes_from_shape_to_shape() {
    let keys = [vec![(0, 0, 0.)], vec![(3, 4, 1.), (7, 2, 0.5), (0, 0, 0.)]];
    let mut m = fight::Mood::new(9);
    m.start(0, 0);
    let mut seen = vec![];
    for _ in 0..7 {
        m.play(&keys);
        seen.push([0, 3, 7].map(|k| m.now[1][k]));
    }
    // (half of the last one is left: nothing takes it back)
    let held = [0., 0., 0.5];
    let to = [[0.75, 0.25, 0.], [0.5, 0.5, 0.], [0.25, 0.75, 0.], [0., 1., 0.], [0., 0.5, 0.25], held, held];
    assert_eq!(seen, to);
    assert_eq!(m.now[0], fight::REST[0]);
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
                (p, stop) = g.keep(p, p + way * 0.1, 0);
                if stop.is_some() {
                    break;
                }
            }
            let Some(stop) = stop else { continue };
            for line in [stop.out.perp(), -stop.out.perp(), stop.out, -stop.out] {
                let mut line = line;
                let at = [-0.5, 0.5].map(|x| g.keep(p, p + stop.out * 0.5 + line * x, 0).0);
                let mut c = Camera::default();
                for _ in 0..240 {
                    let (at, mid) = (at.to_vec(), (at[0] + at[1]) * 0.5);
                    c.follow(
                        &Shot {
                            alone: None,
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
/// The game on the pak `OK_DOA3_PAK` names, with calls as strict as the engine's; without one there is nothing to test.
/// (each test opens its own: they run beside each other)
pub fn open() -> Result<Option<Player>> {
    let Some(path) = std::env::var_os("OK_DOA3_PAK") else { return Ok(None) };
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
            // (none: only stops its voice)
            assert!(path.is_empty() || pak.size(path).is_some());
            Some(vec![])
        }
        Call::Exit(e) | Call::Log(e) => panic!("{e}"),
        _ => Some(vec![]),
    });
    Player::open().map(Some)
}
fn quick() -> bool {
    std::env::var_os("OK_DOA3_QUICK").is_some()
}

#[test]
fn everything_is_drawn() -> Result<()> {
    let Some(mut app) = open()? else { return Ok(()) };
    crate::view::left_out(&mut app)?;
    if !quick() {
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
    for id in 0..if quick() { 0 } else { app.data.fighters.len() } {
        for costume in 0..app.data.fighters[id].costumes.len() {
            app.session.picks[0] = Pick { id, costume };
            app.session.go(Page::Gallery);
            app.view.draw(&app.data, &app.session, 1.7)?;
        }
    }
    Ok(())
}
/// Every fighter's words when they win, every arena's own sounds, and the movies: the start of each, and all of one.
#[test]
fn what_is_heard_and_shown() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let there = |path: &str| sdk::file_size(&format!("assets/{path}")).is_some_and(|n| n > 0);
    for f in &app.data.fighters {
        // (one of them never says a word)
        assert!(f.poses().len() > 3 && !f.intros.is_empty(), "{}", f.name);
        assert!(f.wins.iter().all(|s| !s.shots.is_empty() && s.text.is_some() != (f.id == "bni")), "{}", f.name);
        let poses: Vec<_> = f.intros.iter().chain(&f.wins).map(|s| f.action(s.act).0).collect();
        let of = |m: u16| f.script(m).into_iter().flat_map(|s| s.1.iter()).map(|s| s[1]).filter(|n| *n >= 0x8000);
        for id in poses.iter().flat_map(|&m| of(m)) {
            assert!(there(&format!("doa3/sounds/line_{:03}.flac", id & 0x7fff)), "{}: {id:x}", f.name);
        }
    }
    let loud: Vec<_> = app.data.arenas.iter().filter(|a| !a.sounds.is_empty()).map(|a| a.id.as_str()).collect();
    assert!(app.data.arenas.iter().flat_map(|a| &a.sounds).all(|s| there(s.path())));
    eprintln!("arenas that are heard: {loud:?}");
    assert!(loud.contains(&"bea") && loud.len() > 6);
    for (i, film) in app.data.movies.iter().enumerate() {
        let mut m = crate::movie::Movie::open(film)?;
        assert!(app.data.star(film).is_some() || matches!(film.id.as_str(), "opening" | "staff"));
        let start = std::time::Instant::now();
        // (each picture is shown at a speed one can keep up with; at the end the last one stays)
        let (mut new, frames) = (0, if i == 0 { film.seconds as usize * 60 } else { 120 });
        for t in 0..frames {
            new += usize::from(m.play(t as f32 / 60.)?);
        }
        let each = start.elapsed().as_secs_f32() * 1000. / new.max(1) as f32;
        eprintln!("{}: {:.0} s, {new} pictures of {frames} frames, {each:.1} ms each", film.id, film.seconds);
        assert!((frames / 2 - 3..=frames / 2 + 3).contains(&new));
        // (one who is far behind catches up)
        for _ in 0..200 {
            m.play(film.seconds.min(20.))?;
        }
    }
    Ok(())
}
/// An intro each, the last of the fight once more from two sides, and the winner's pose.
#[test]
fn a_match_has_its_intros_its_replay_and_its_pose() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    let who = ["ryu", "nin"].map(|id| all.iter().position(|f| f.id == id).unwrap_or(0));
    let mut f = Fight::new(Mode::Versus, &who, Rules::default());
    f.introduce(all);
    let (mut seen, mut words) = (vec![], vec![]);
    let mut heard = 0;
    // (who speaks moves the lips, and shuts them for the fight; the pack may be from before there were any)
    let mut lips = [0f32; 2];
    for t in 0..3000 {
        f.tick(all, &Input::default());
        let wide = |p: &fight::Player| 1. - p.mood.now[1][0];
        if let Phase::Intro(i, _) = f.phase {
            lips[i] = lips[i].max(wide(&f.players[i]));
        }
        if t == 690 {
            assert!(f.players.iter().all(|p| p.doing != Doing::Free || wide(p) == 0.));
        }
        heard += f.cues.iter().filter(|c| matches!(c, Cue::Speech(..))).count();
        words.extend(f.words.clone().filter(|w| words.last() != Some(w)));
        let now = match f.phase {
            Phase::Intro(i, _) => ["intro 0", "intro 1"][i],
            Phase::Ready(_) => "ready",
            Phase::Play => "play",
            Phase::Replay(_) => "replay",
            _ => "result",
        };
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        if t == 700 {
            f.players[1].hp = 0;
        }
        if f.round == 2 {
            break;
        }
    }
    assert_eq!(seen, ["intro 1", "intro 0", "ready", "play", "result", "replay", "result", "ready"]);
    assert_eq!(words[..2], ["Prepare yourself, Hayabusa!", "Come!"]);
    assert!(words.len() == 3 && heard >= 3, "{words:?} {heard}");
    assert!(all[0].mood(8).is_none() || lips.iter().all(|&l| l > 0.5), "{lips:?}");
    Ok(())
}
#[test]
fn walls_and_heads() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    heads(&app.data);
    close_to_walls(&app.data)
}
/// Everybody is thrown at everything that stands by itself: they take it, and what breaks leaves its pieces.
#[test]
fn things_break() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let (all, mut broke, mut hit) = (&app.data.fighters, 0, 0);
    for arena in app.data.arenas.iter().filter(|a| !a.things.is_empty()) {
        let ground = arena.ground()?;
        ensure!(
            ground.things.iter().filter(|t| t.kind == 0).all(|t| t.at.distance(ground.start) > 1.),
            "{}: a thing at the start",
            arena.id
        );
        let sets: Vec<_> = arena.things.iter().filter_map(|t| t.pieces).collect();
        ensure!(sets.is_empty() || arena.pieces.is_some(), "{} has no pieces", arena.id);
        for (k, t) in ground.things.iter().enumerate().filter(|t| t.1.kind == 0) {
            let mut f = Fight::new(Mode::Watch, &[k % all.len(), (k + 1) % all.len()], Rules::default());
            f.stand(ground.clone());
            f.phase = Phase::Play;
            if f.throw_at(all, 0, k) {
                hit += 1;
                ensure!(f.broken >> k & 1 == u64::from(t.breaks), "{} {k}", arena.id);
                ensure!(f.blows.iter().any(|b| b.0 == k), "{} {k}: nothing to see", arena.id);
                broke += usize::from(t.breaks);
            }
        }
        println!("{}: {} things, hit {hit}, broke {broke}", arena.id, arena.things.len());
    }
    ensure!(broke > 20 && hit > broke, "{hit} hit, {broke} broke");
    Ok(())
}
/// Who flies along a wall takes it on that side, and is not hurt as much; nearly along it nothing happens.
#[test]
fn walls_at_a_slant() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let (all, mut hits) = (&app.data.fighters, [0; 4]);
    for arena in &app.data.arenas {
        let ground = arena.ground()?;
        for n in 0..32 {
            for (k, turn) in [0.2, 0.8, -0.8, 1.3].into_iter().enumerate() {
                let mut f = Fight::new(Mode::Watch, &[n % all.len(), (n + 1) % all.len()], Rules::default());
                f.stand(ground.clone());
                f.phase = Phase::Play;
                let Some(out) = f.throw_along(all, n, turn, 1. + (n % 2) as f32 * 0.2, n % 4 < 2) else { continue };
                // (in the small ones the other would be in the way)
                if f.players[0].pos.distance(f.players[1].pos) < 2.5 {
                    continue;
                }
                let life = f.players[0].hp;
                let slants = [0x427d, 0x427e, 0x427f, 0x4280].map(|r| all[n % all.len()].reaction(r).map(|r| r.0));
                for _ in 0..30 {
                    f.tick(all, &Input::default());
                    let (motion, mirrored) = f.shows(0);
                    if slants.contains(&Some(motion)) {
                        ensure!(life - f.players[0].hp == 5, "{} {n} {turn}: {life}", arena.id);
                        hits[k] += 1;
                        if hits[k] < 4 {
                            println!("{} {n} {turn}: {motion:x} {mirrored} out {out}", arena.id);
                        }
                        break;
                    }
                }
            }
        }
    }
    println!("{hits:?}");
    ensure!(hits[1] > 100 && hits[2] > 100 && hits[1] + hits[2] > 8 * (hits[0] + hits[3]), "{hits:?}");
    Ok(())
}
/// Who is thrown over an edge bursts the wall there, if it can, and what comes down with them is seen below.
#[test]
fn walls_burst_in_a_fall() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let (all, mut burst, mut came) = (&app.data.fighters, 0, 0);
    for arena in &app.data.arenas {
        let Some(falls) = &arena.falls else { continue };
        let ground = arena.ground()?;
        for (n, edge) in ground.edges().into_iter().enumerate() {
            let mut f = Fight::new(Mode::Watch, &[n % all.len(), (n + 1) % all.len()], Rules::default());
            f.stand(ground.clone());
            f.phase = Phase::Play;
            let mut rolls = f.clone();
            if !f.throw_over(all, edge, false) {
                continue;
            }
            ensure!(!rolls.throw_over(all, edge, true), "{}: one who rolls goes over at {}", arena.id, edge.0);
            let panels = ground.panel(edge.0).is_some();
            let gone = (0..300).any(|_| f.tick(all, &Input::default()) == Event::Drop);
            ensure!(gone, "{}: nobody falls at {}", arena.id, edge.0);
            ensure!(f.broken.count_ones() == u32::from(panels), "{}: {:b} burst", arena.id, f.broken);
            burst += usize::from(panels);
            for to in &falls.to {
                let below = app.data.arenas.iter().find(|a| a.id == *to).with_context(|| format!("no {to}"))?;
                let mut f = f.clone();
                // (only the tower has two ways down: a window is the way to the street)
                let letters = below.things.iter().filter(|t| t.kind == ground::LETTER).count();
                if arena.id == "hon" && f.inside() == (letters > 0) {
                    continue;
                }
                f.land(all, below.ground()?, falls.damage);
                // (past the sign, letter by letter, to the street)
                if letters > 0 {
                    let time = f.time;
                    let most = (0..290).map(|_| (f.tick(all, &Input::default()), f.broken.count_ones()).1);
                    let most: Vec<_> = most.collect();
                    ensure!(most.windows(2).all(|w| w[1] - w[0] < 2), "{most:?}");
                    // (one crash, with the first of them)
                    let crash = |t: &ground::Post| t.kind == ground::LETTER && !t.sounds.is_empty();
                    ensure!(below.things.iter().filter(|t| crash(t)).count() == 1, "{to}: no crash");
                    // (and the window they came out of)
                    ensure!(f.broken.count_ones() as usize == letters + 1, "{:b} burst", f.broken);
                    ensure!(time - f.time < 130 && f.players.iter().all(|p| p.height < 1.), "still up there");
                    came += letters;
                    continue;
                }
                // (they lie there until the other one has come down and stands)
                let mut g = f.clone();
                let mut both = (0..240).map(|_| {
                    g.tick(all, &Input::default());
                    [&g.players[0], &g.players[1]].map(|p| p.doing)
                });
                let stands = both.find(|d| !matches!(d[1], Doing::Jump | Doing::JumpAttack | Doing::Land));
                let lies = stands.context("nobody comes after them")?[0];
                ensure!(lies == Doing::Down, "{to}: {lies:?} as the other one stands");
                let again = below.falls.as_ref().is_some_and(|f| f.to.contains(&arena.id));
                let debris = below.things.iter().filter(|t| t.kind == ground::DEBRIS && !again).count();
                ensure!(f.blows.len() == debris && f.broken == 0, "{to}: {:?}", f.blows);
                came += debris;
            }
        }
        println!("{}: {burst} burst, {came} came down", arena.id);
    }
    ensure!(burst > 5 && came > 5, "{burst} burst, {came} came down");
    Ok(())
}
/// Off Lorelei's balcony one falls onto the roof, and from there into the courtyard or onto the terrace.
#[test]
fn lorelei_goes_down_over_the_roof() -> Result<()> {
    let Some(mut app) = open()? else { return Ok(()) };
    app.session.page = Page::Battle;
    let mut ways = std::collections::BTreeSet::new();
    for (k, arena) in app.data.arenas.iter().enumerate().filter(|a| a.1.id.starts_with("cas")) {
        let ground = arena.ground()?;
        for edge in ground.edges() {
            let mut f = Fight::new(Mode::Watch, &[0, 1], Rules::default());
            f.stand(ground.clone());
            f.phase = Phase::Play;
            if f.throw_over(&app.data.fighters, edge, false) {
                (app.session.arena, app.session.below, app.session.game) = (k, None, Some(f));
                let next = app.session.next(&app.data)?.context("nothing below")?;
                ways.insert((arena.id.as_str(), app.data.arenas[next].id.as_str()));
            }
        }
    }
    let all = [("cas", "cas1"), ("cas1", "cas2"), ("cas1", "cas3"), ("cas2", "cas3"), ("cas3", "cas4")];
    ensure!(ways.iter().eq(&all), "{ways:?}");
    Ok(())
}
/// In a tag battle every fighter has a throw with every partner: that one comes, stays, and the other goes.
#[test]
fn throws_with_the_partner() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    let arena = app.data.arenas.iter().find(|a| a.id == "chn").context("no arena")?;
    let (mut own, mut others) = (0, 0);
    for a in 0..all.len() {
        for b in (0..all.len()).filter(|&b| b != a) {
            let mut from: Vec<_> = all[a].paired.iter().map(|p| p.from).filter(|&n| n != 0xffff).collect();
            from.sort_unstable();
            from.dedup();
            for n in from {
                let foe = (a + b) % all.len();
                let mut fight = Fight::new(Mode::Tag, &[a, foe, b, foe], Rules::default());
                fight.stand(arena.ground()?);
                fight.phase = Phase::Play;
                fight.com = [false; 4];
                if !fight.throw_now(all, n) {
                    continue;
                }
                let names = format!("{} and {}, {n}", all[a].name, all[b].name);
                let help = fight.help.as_ref().with_context(|| format!("{names}: nobody comes"))?;
                let pair = help.player.doing == Doing::Throw;
                *(if pair { &mut own } else { &mut others }) += 1;
                let life = fight.players[1].hp;
                let (mut most, mut changed, mut close) = (0_f32, 0, 9_f32);
                for tick in 0..400 {
                    // (how far one goes in a tick besides what the motion itself has: some of the disc's are cut)
                    let hips = |p: &fight::Player| (p.seen(all)[2].1, p.motion, p.frame);
                    let more = |p: &fight::Player, was: (Vec3, u16, u16)| {
                        let f = p.from(all);
                        let own =
                            if p.motion == was.1 { f.root(was.1, p.frame).distance(f.root(was.1, was.2)) } else { 0. };
                        p.seen(all)[2].1.distance(was.0) - own
                    };
                    let foe = hips(&fight.players[1]);
                    let mate = fight.help.as_ref().map(|h| hips(&h.player));
                    fight.tick(all, &Input::default());
                    most = most.max(more(&fight.players[1], foe));
                    if let (Some(was), Some(h)) = (mate, &fight.help) {
                        most = most.max(more(&h.player, was));
                        close = close.min(h.player.pos.distance(fight.players[1].pos));
                    }
                    if changed == 0 && fight.players[0].pick == 2 {
                        changed = tick;
                        if let Some(from) = mate {
                            most = most.max(more(&fight.players[0], from));
                        }
                    }
                }
                let lost = life - fight.players[1].hp;
                println!("{names}: {pair} after {changed}, {lost} lost, {close:.1} near, a step of {most:.2}");
                ensure!(changed > 0 && fight.help.is_none(), "{names}: the partner does not stay");
                ensure!(lost > 0, "{names} does nothing");
                ensure!(most < 0.6, "{names}: a jump of {most}");
            }
        }
    }
    println!("{own} throws of pairs, {others} of others");
    ensure!(own > 80 && others > 100);
    Ok(())
}
/// All throws that end at a wall do so next to one, and nobody ends up in it.
#[test]
fn throws_at_walls() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    let arena = app.data.arenas.iter().find(|a| a.id == "chn").context("no arena")?;
    let (ground, mut count) = (arena.ground()?, 0);
    for (id, f) in all.iter().enumerate() {
        for n in 0..f.walled.len() {
            let mut fight = Fight::new(Mode::Watch, &[id, (id + 1) % all.len()], Rules::default());
            fight.stand(ground.clone());
            // (nobody strikes besides)
            fight.com = [false; 4];
            fight.phase = Phase::Play;
            let Some((did, becomes)) = fight.throw_at_wall(all, n) else {
                let w = &f.walled[n];
                // (the disc leaves the motions of some out)
                let there = [w.0, w.0 + 1, w.1, w.1 + 1].iter().all(|&a| f.can(a));
                ensure!(!there, "{} {:x}: no throw at the wall", f.name, w.0);
                continue;
            };
            let others = f.walled.iter().filter(|w| w.0 == f.walled[n].0).map(|w| w.1);
            ensure!(others.clone().any(|o| o == did), "{} {:x}: {did:x} and not {becomes:x}", f.name, f.walled[n].0);
            count += 1;
            let life = fight.players[1].hp;
            for _ in 0..400 {
                let from = fight.players.iter().map(|p| p.pos).collect::<Vec<_>>();
                fight.tick(all, &Input::default());
                for (p, from) in fight.players.iter().zip(from) {
                    ensure!(ground.free(from, p.pos) == 1., "{} {did:x} goes through the wall", f.name);
                }
            }
            // (the disc has two that do nothing)
            let hurts = f.throws.get(usize::from(f.action(did).3)).is_none_or(|t| t.damage.iter().any(|&d| d > 0));
            ensure!(!hurts || fight.players[1].hp < life, "{} {did:x} does nothing", f.name);
        }
    }
    println!("{count} throws at walls");
    ensure!(count > 70, "only {count}");
    Ok(())
}
#[test]
fn fights_of_four() -> Result<()> {
    open()?.map_or(Ok(()), |app| four(&app.data))
}
#[test]
fn tag_and_team_battles() -> Result<()> {
    open()?.map_or(Ok(()), |app| benches(&app.data))
}
#[test]
fn everybody_fights() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let count = app.data.fighters.len();
    let mut seen: HashMap<Doing, usize> = HashMap::new();
    let (mut hits, mut drops, mut slams, mut silent) = (0, 0, 0, 0);
    let mut moves = std::collections::HashSet::new();
    let (mut words, mut ticks) = (HashMap::new(), 0u32);
    for id in 0..count {
        let all = &app.data.fighters;
        let mut f = Fight::new(Mode::Demo, &[id, (id + 1) % count], Rules::default());
        let mut arena = &app.data.arenas[id % app.data.arenas.len()];
        f.stand(arena.ground()?);
        for tick in 0..60_000 {
            assert!(tick < 50_000, "{id} never ends");
            let from = f.players.iter().map(|p| p.pos).collect::<Vec<_>>();
            let event = f.tick(all, &Input::default());
            let ground = f.ground.clone().context("no ground")?;
            // (a replay starts and ends somewhere else)
            let jumps = matches!(f.phase, Phase::Ready(_) | Phase::Drop(..) | Phase::Replay(_));
            let inside = !jumps && !matches!(f.phase, Phase::Result(n) if n == crate::fight::REPLAY + 1);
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
                assert!((-90. ..200.1).contains(&p.height), "{id} {}", p.height);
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
    Ok(())
}
#[test]
fn the_computer_punishes_and_combines() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    for skill in 0..3 {
        // (hits in a row: 1, 2, 3, 4, 5 and more; holds; throws; ticks)
        let (mut rows, mut words, mut throws, mut ticks) = ([0u32; 5], HashMap::new(), 0, 0);
        for id in 0..all.len() {
            let rules = Rules { skill, ..Rules::default() };
            let mut f = Fight::new(Mode::Demo, &[id, (id + 7) % all.len()], rules);
            let mut last = [0; 2];
            while !f.finished() && ticks < 900_000 {
                let before = [0, 1].map(|i| f.players[i].doing);
                f.tick(all, &Input::default());
                if f.phase != Phase::Play {
                    continue;
                }
                ticks += 1;
                for i in 0..2 {
                    let now = f.players[i].combo;
                    if now < last[i] {
                        rows[usize::from(last[i]).min(5) - 1] += 1;
                    }
                    last[i] = now;
                    throws += usize::from(f.players[i].doing == Doing::Thrown && before[i] != Doing::Thrown);
                }
                if let Some((w, 60, _)) = f.word {
                    *words.entry(w).or_insert(0) += 1;
                }
            }
        }
        eprintln!("skill {skill}: {rows:?} in a row, {throws} thrown, {words:?}, {} s", ticks / 60);
        let (long, holds) = (rows[2..].iter().sum::<u32>(), words.get("HOLD").copied().unwrap_or(0));
        assert!(skill == 0 || (long >= 30 && holds >= 35), "{long} combinations, {holds} holds");
    }
    Ok(())
}
#[test]
fn a_real_pak() -> Result<()> {
    let Some(mut app) = open()? else { return Ok(()) };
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
            None if app.data.movies.is_empty() => assert_eq!(app.session.page, Page::Menu, "a locked mode opens"),
            None => {
                // to the last movie by the row above it, in, and out of it by any key
                assert_eq!((app.session.page, app.data.movies.len()), (Page::Theater, 18));
                press(&mut app, &[Key::Left, Key::Up, Key::Down, Key::Start])?;
                assert_eq!(app.session.page, Page::Movie(17, After::Theater));
                press(&mut app, &[Key::Start])?;
                assert_eq!(app.session.page, Page::Theater);
                press(&mut app, &[Key::Back])?;
            }
            Some(mode) => {
                if matches!(mode, Mode::Versus | Mode::Tag | Mode::Team) {
                    assert_eq!(app.session.page, Page::Party);
                    press(&mut app, &[Key::Start])?;
                }
                // (a START for each fighter of a side's bench)
                for i in 2..if mode.bench() { app.session.count() } else { 2 } {
                    press(&mut app, &[Key::Start])?;
                    assert_eq!(app.session.page, Page::Select(i - 1));
                }
                if mode.bench() {
                    let last = app.session.count() - 1;
                    press(&mut app, &[Key::Start, Key::Right, Key::Start, Key::Start])?;
                    let f = app.session.game.as_ref().context("no fight")?;
                    assert_eq!((last, f.mode, f.players.len()), (f.bench.iter().flatten().count() + 1, *mode, 2));
                    press(&mut app, &[Key::Start, Key::Up, Key::Start])?;
                    assert_eq!(app.session.page, Page::Menu, "{i}");
                    press(&mut app, &[Key::Right, Key::Back])?;
                    continue;
                }
                let first = Page::Select(0);
                assert_eq!(app.session.page, first);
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
                if let Page::Movie(_, after) = app.session.page {
                    // the ending, and who is still pressing does not miss it
                    assert_eq!((*mode, after), (Mode::Story, After::Clear));
                    press(&mut app, &[Key::Start])?;
                    app.session.time = 60;
                    press(&mut app, &[Key::Start])?;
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

/// Tag and team battles between computers, on two machines at once: each match ends, and with the right one ahead.
fn benches(data: &Catalog) -> Result<()> {
    let all = &data.fighters;
    let (mut swaps, mut drops) = (0, 0);
    for seed in 0..10 {
        let mode = if seed % 2 == 0 { Mode::Tag } else { Mode::Team };
        let size = if mode == Mode::Tag { 2 } else { 1 + seed / 2 };
        let ids: Vec<_> = (0..2 * size).map(|i| (seed * 5 + i * 7) % all.len()).collect();
        let rules = Rules { rounds: if mode == Mode::Tag { 1 } else { size as u8 }, ..Rules::default() };
        let mut both = [0, 1].map(|_| Fight::new(mode, &ids, rules));
        let mut arena = &data.arenas[[5, 1, 12, 2, 21][seed % 5]];
        for f in &mut both {
            f.stand(arena.ground()?);
            f.com = [seed > 3, true, true, true];
        }
        let mut here = [0, 1];
        for tick in 0.. {
            assert!(tick < 60_000, "{seed} never ends");
            // (a person who hits a little, and asks for the partner now and then)
            let pad = if tick % 400 < 3 { 7 } else { [button::RIGHT, 1, 0, 2][tick / 9 % 4] };
            let input = Input { pads: [pad, 0, 0, 0], ..Default::default() };
            let [a, b] = both.each_mut().map(|f| f.tick(all, &input));
            assert_eq!((&a, both[0].hash()), (&b, both[1].hash()), "{seed} at {tick}");
            let f = &both[0];
            // everybody is there once, and on the side that chose them
            let waits = f.bench.iter().enumerate().flat_map(|(i, b)| b.iter().map(move |w| (i, w.pick)));
            let mut picks: Vec<_> = f.players.iter().enumerate().map(|(i, p)| (i, p.pick)).chain(waits).collect();
            assert!(picks.iter().all(|p| p.0 == p.1 % 2), "{picks:?}");
            picks.sort_unstable();
            picks.dedup();
            assert!(mode == Mode::Team || picks.len() == 4, "{picks:?}");
            for p in f.players.iter().chain(f.leaving.iter().map(|l| &l.0)) {
                assert!(p.pos.is_finite() && p.fighter == ids[p.pick] && p.seen(all)[1].0.is_finite());
                assert!(p.hp <= p.rest.max(p.hp) && p.hp <= rules.life);
            }
            let now = [f.players[0].pick, f.players[1].pick];
            swaps += usize::from(now != here);
            here = now;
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
        let f = &both[0];
        if let Some(won) = f.champion() {
            let lost = f.bench[1 - won].iter().map(|w| w.hp).sum::<u16>() + f.players[1 - won].hp;
            assert!(lost == 0 || f.over(), "{seed}: {lost} left on the side that lost");
        }
    }
    assert!(swaps > 10, "{swaps} changes");
    eprintln!("tag and team: {swaps} changes, {drops} drops");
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

#[test]
fn mirrored_twice_is_the_same() {
    let (pos, face) = (Vec2::new(2., -1.), Vec2::from_angle(0.7));
    let b: Bones = std::array::from_fn(|i| {
        let q = Quat::from_euler(EulerRot::XYZ, i as f32, 0.3 * i as f32, 1.);
        (q, Vec3::new(i as f32 * 0.1, 1., 0.4))
    });
    let m = mirrored(&b, pos, face);
    let side = |p: Vec3| (Vec2::new(p.x, p.z) - pos).perp_dot(face);
    assert!((side(m[3].1) + side(b[9].1)).abs() < 1e-5 && (m[3].1.y - b[9].1.y).abs() < 1e-5);
    for (a, b) in mirrored(&m, pos, face).iter().zip(&b) {
        assert!(a.0.dot(b.0).abs() > 0.9999 && a.1.distance(b.1) < 1e-4);
    }
}

/// Every reaction an attack asks for has a motion, whichever side it comes from.
#[test]
fn reactions_have_motions() -> Result<()> {
    let Some(player) = open()? else { return Ok(()) };
    let all = &player.data.fighters;
    let (mut count, mut none) = (0, vec![]);
    for (f, g) in all.iter().zip(all.iter().cycle().skip(1)) {
        for (n, a) in f.attacks.iter().enumerate() {
            for &id in &a.reactions {
                for id in [id, id + u16::from(id < react::PAIRS)] {
                    let h = if id >= react::THEIRS { f } else { g };
                    let Some(r) = h.reaction(id) else { continue };
                    count += 1;
                    if !h.has(r.0) {
                        none.push((f.name.as_str(), n, id, r.0));
                    }
                }
            }
        }
    }
    println!("{count} reactions, {} without a motion", none.len());
    // (the disc really has none for this one)
    assert!(count > 30_000 && none.iter().all(|n| n.2 == 0x42b9), "{none:x?}");
    Ok(())
}
/// Those who fight do not stand in each other.
#[test]
fn bodies_stay_apart() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    // ticks with the hips nearer than each of these, and all
    let mut near = [0; 6];
    for n in 0..all.len() {
        let mut f = Fight::new(Mode::Watch, &[n, (n + 5) % all.len()], Rules::default());
        f.phase = Phase::Play;
        for _ in 0..60 * 30 {
            f.tick(all, &Input::default());
            let [a, b] = [&f.players[0], &f.players[1]];
            use fight::Doing::{Down, Throw, Thrown};
            if [a, b].iter().all(|p| !matches!(p.doing, Down | Throw | Thrown)) {
                let far = a.pos.distance(b.pos);
                for (count, d) in near.iter_mut().zip([0.2, 0.3, 0.4, 0.5, 0.6, f32::MAX]) {
                    *count += u32::from(far < d);
                }
            }
        }
    }
    println!("{near:?}");
    ensure!(near[5] > 10000 && near[1] * 50 < near[5], "{near:?}");
    Ok(())
}

/// Nobody changes their feet out of nothing as a move ends: many end as the stance's mirror, and one stands so then.
#[test]
fn moves_end_as_one_stands() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    for (i, f) in all.iter().enumerate() {
        let acts =
            f.sets.iter().flatten().filter(|c| commands::plain(c, data::NONE)).filter_map(|c| commands::action(c));
        let mut acts: Vec<_> = acts.filter(|&n| f.can(n) && data::state::strikes(f.action(n).2)).collect();
        acts.sort_unstable();
        acts.dedup();
        let far = |n: u16| Fight::new(Mode::Watch, &[i, i], Rules::default()).ends(all, n);
        let ends: Vec<_> = acts.iter().filter_map(|&n| Some((n, far(n)?))).collect();
        let turned = ends.iter().filter(|e| e.1.1).count();
        let jumps: Vec<_> = ends.iter().filter(|e| e.1.0 > 0.5).map(|e| format!("{:x} {:.2}", e.0, e.1.0)).collect();
        println!("{}: {} moves, {turned} mirrored, jump: {jumps:?}", f.name, ends.len());
        // (the last one always stands the same way)
        ensure!((turned > 0 || f.id == "bni") && jumps.len() * 3 < ends.len() * 2, "{}", f.name);
    }
    Ok(())
}

/// Who stands free looks the other in the eyes, whoever it is, while they fight: not at the floor.
#[test]
fn eyes_meet() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    let mut off = vec![];
    for a in 0..all.len() {
        for b in [0, 12] {
            let mut f = Fight::new(Mode::Watch, &[a, b], Rules::default());
            f.stand(app.data.arenas[0].ground()?);
            let mut free = 0;
            for _ in 0..3000 {
                f.tick(all, &Input::default());
                let p = &f.players;
                let both = f.phase == Phase::Play && p.iter().all(|p| p.doing == Doing::Free);
                free = if both && p[0].pos.distance(p[1].pos) > 1. { free + 1 } else { 0 };
                // (by then the heads are there)
                if free > 15 {
                    let seen = [0, 1].map(|i| p[i].seen(all));
                    let eye = |i: usize| seen[i][15].1.midpoint(seen[i][16].1);
                    off.extend(
                        [0, 1].map(|i| (seen[i][1].0 * Vec3::Z).angle_between(eye(1 - i) - eye(i)).to_degrees()),
                    );
                }
            }
        }
    }
    off.sort_by(f32::total_cmp);
    let at = |k: usize| off.get(off.len() * k / 100).copied().unwrap_or(180.);
    println!("{} looks: half within {}, most within {}", off.len(), at(50), at(95));
    ensure!(off.len() > 300 && at(50) < 5. && at(95) < 20., "{}: {} {}", off.len(), at(50), at(95));
    Ok(())
}
/// Jann Lee hops, then goes on without a jump into the stance he stays in.
#[test]
fn a_stance_goes_on_into_the_next() -> Result<()> {
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    for a in 0..all.len() {
        let mut f = Fight::new(Mode::Practice, &[a, 1], Rules::default());
        f.stand(app.data.arenas[0].ground()?);
        let mut was: Option<Vec<Vec3>> = None;
        for t in 0..600 {
            f.tick(all, &Input::default());
            let now: Vec<_> = f.players[0].seen(all).iter().take(15).map(|b| b.1).collect();
            let far = was.iter().flatten().zip(&now).map(|(a, b)| a.distance(*b)).fold(0., f32::max);
            assert!(t < 100 || far < 0.2, "{} at {t}: {far}", all[a].name);
            was = Some(now);
        }
        assert_eq!(f.players[0].action, if all[a].name == "Jann Lee" { 0x102 } else { 0 });
    }
    Ok(())
}
/// Nobody is seen in the floor, nor (but for throws and blows) in the other one.
#[test]
fn bodies_are_solid() -> Result<()> {
    use kumite_assets::console::formats::gltf_model::ModelData;
    use ok_doa3_converter::character::BONE_NAMES;
    let Some(app) = open()? else { return Ok(()) };
    let all = &app.data.fighters;
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(std::env::var("OK_DOA3_PAK")?)?))?;
    let mut skins = vec![];
    for f in all {
        let name = format!("assets/{}", f.costumes[0].trim_start_matches("assets/"));
        let size = pak.size(&name).with_context(|| format!("no {name}"))?;
        let bytes = pak.read_part(&name, 0, size as _)?;
        let m = ModelData::from_glb(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
        let joints = crate::glb::Info::read(&bytes)?.skins(&bytes)?;
        let bones: Vec<_> = BONE_NAMES.iter().filter_map(|b| m.nodes.iter().position(|n| n.name == *b)).collect();
        skins.push(crate::view::outline(&m, &joints[0], &bones));
    }
    let (mut lying, mut float, mut sunk) = (0, 0, [0; 2]);
    let mut close: std::collections::BTreeMap<String, [u32; 2]> = Default::default();
    for seed in 0..38 {
        let (i, j) = (seed % all.len(), (seed * 7 + 5) % all.len());
        let mut g = Fight::new(Mode::Watch, &[i, j], Rules::default());
        g.stand(app.data.arenas[seed % app.data.arenas.len()].ground()?);
        for t in 0..2400 {
            g.tick(all, &Input::default());
            if g.phase != Phase::Play || t % 4 != 0 {
                continue;
            }
            let mut both = vec![];
            for p in &g.players {
                let (bones, skin) = (p.seen(all), &skins[p.fighter]);
                let low = |b: &crate::data::Bones| {
                    skin.iter().map(|s| (b[s.0].1 + b[s.0].0 * s.1).y - p.floor).fold(f32::MAX, f32::min)
                };
                let rests = crate::view::rest_on(&bones, skin, p.floor);
                assert!(rests.iter().all(|b| b.0.is_finite() && b.1.is_finite()));
                sunk[0] += usize::from(low(&bones) < -0.03);
                sunk[1] += usize::from(low(&rests) < -0.03);
                if p.doing == Doing::Down {
                    lying += 1;
                    float += usize::from(low(&rests) > 0.05);
                }
                both.push(rests);
            }
            let d = [g.players[0].doing, g.players[1].doing];
            let lie = d.contains(&Doing::Down);
            let mut who = d.map(|d| format!("{d:?}"));
            who.sort();
            let e = close.entry(who.join("+")).or_default();
            e[0] += 1;
            e[1] += u32::from(crate::fight::inside(&both[0], &both[1], lie).0 > 0.08);
        }
    }
    ensure!(sunk[0] > 1000 && sunk[1] < 20, "in the floor {sunk:?}");
    ensure!(lying > 1000 && float * 20 < lying, "{float} of {lying} float");
    for who in ["Free+Free", "Down+Free", "Attack+Free", "Attack+Blocked"] {
        let [all, bad] = close[who];
        ensure!(all > 100 && bad * 50 < all, "{who}: {bad} of {all} in each other");
    }
    Ok(())
}
