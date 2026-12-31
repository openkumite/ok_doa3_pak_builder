# ok_doa3_pak_builder

Makes Dead or Alive 3's game pak for [OpenKumite](https://github.com/openkumite/openkumite) from your own Xbox disc (USA).

> **Unofficial.** Not affiliated with, endorsed or sponsored by Koei Tecmo. Dead or Alive is a trademark of Koei Tecmo.
> This repository contains no game data: you need your own legally obtained disc. Do not ask for, or share, disc images or
> paks.

```sh
sh build_logic.sh
cargo run --release -- doa3 doa3.pak --doa3 "/path/to/disc.iso"
```

Open the pak with `openkumite doa3.pak`, or add it in the launcher. It holds data from your disc: keep it for your own use.
It takes about 4.5 GB. The movies are 3.4 GB of it and the music half a GB; `--help` tells how to leave them out.

## The game

An alpha: a game of its own with the disc's moves, not a port of DOA3's engine. All 18 fighters with their 67 costumes, 26
arenas (a blow over an edge leads down to the next), the disc's music and sounds.

The menus are DOA3's own, with the disc's pictures at its places: title, mode, character and stage select, the bars and
the announcer's words, the pause.

- **Story**: eight fights, Genra last, then the fighter's ending. **Time Attack**: the same against the clock. **Survival**: one life for all.
- **Versus**: one against one, **two against two** or a **free for all** of four; J on a choice gives a player to the
  computer or to a person. Here, or online with up to four computers. **Watch**. **Sparring**.
- **Options**: difficulty, match point, life gauge, round time; and a gallery of every motion.
- **Tag Battle**: two teams of two, one of each at a time. All three buttons (punch, kick and guard) change the partner,
  who gets back half of what they lost while they wait. A throw brings the partner in, and pairs who
  know each other throw together. A round is lost when both are out.
- **Team Battle**: up to five a side, one after the other; who wins keeps their life for the next.
- **Theater**: every fighter's ending from the start, the opening and the staff roll. (Ein and Genra have no ending.)

| | Keyboard |
| --- | --- |
| Punch, kick | U, I |
| Guard | J, or the guard button |
| Hold (counter) | J with a direction as the blow comes: up and back for high, back for middle, down and back for low (Genra has none) |
| Throw | K near the other one, also with directions |
| Sidestep | tap up or down |
| Jump | hold up |
| Run | forward twice |

On a touch screen the buttons have the game's own names, with P+K, F+K and F+P+K as buttons of their own; the help texts
name whatever one plays with.

Strings, command throws and special moves are the disc's own commands.

Among four, each faces the nearest opponent who still stands. A round ends when one side is left.

### Online

Everybody needs the same pak and a [matchbox](https://github.com/johanhelsing/matchbox) server that all of them reach
(`matchbox_server 0.0.0.0:3536` on one of the computers or elsewhere; its address is `ws://HOST:3536`). In **Versus**,
**Tag Battle** or **Team Battle**, one sets **PLAY ON** to HOST ONLINE and the others to JOIN ONLINE, all with the same battle, number of players, room code and
server. The host's options count; the computer plays who is missing of four. Esc leaves the room.

## From the disc, and not

- **From the disc**: each command and its motion; when a blow hits, with which limb, for how much, at which height, and
  what it does to the one hit, also in a counter, in the air or crouching; how high and far it throws them, by their
  weight; how far and how fast a head turns to the other; how long hits and guards last, critical stuns, when strings go on and when holds catch; throws and holds with
  both sides' motions and the moment they hurt; the sounds of moves, hits and voices, the announcer, each fighter's
  song and ending; what an arena sounds like by itself; the data that hair and clothes swing with; the menus' pictures, letters, texts and most of their places, the
  profiles; how each cloth, metal and skin shines, and the pictures that slide over silk and metal; each arena's floor,
  walls, edges, lights, fog, spray and sparks, and what lies below it; what stands there and breaks, the windows and
  walls that burst where one falls through, their pieces and what comes down with those who fall; throws at walls.
- **Our own**: the camera, trees and lanterns that fade when they hide a fighter, the rules between blows, the flashes, dust and shakes (with the disc's pictures), the slow
  last blow, the mirroring floors, the finer textures of the fighters, the light on skin and from behind, the darker
  corners, the computer's play, the options' steps, how the stage select is laid out, and the fights of four.
- **Estimated**: how early a button may be pressed, jump speeds, how long one lies, and where one lands after a fall
  (what comes down with them was moved there).
- **Not on the disc**: how the partner runs in and throws when the two have no throw of their own; a run and the
  partner's own throw stand in.
- **Left out**: the story's scenes, the scenes at wins, lens flares, and the largest moving things of some stages.

## The project

- `game/`: the game's logic (rules, menus, picture)
- `build_logic.sh`: builds the logic as WASM into `logic/` (not in git), which goes into the pak
- `src/`: the pak builder. [ok_doa3_converter](https://github.com/openkumite/ok_doa3_converter) reads the disc

`sh check.sh` runs every check. With `DOA3_DISC` (the disc image), `OK_DOA3_PAK` (a pak) and `OPENKUMITE` (the engine's
program), the tests use them too.
