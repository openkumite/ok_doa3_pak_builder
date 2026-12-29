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
It takes about 1 GB; without the music (`--help` tells how to leave it out), about half.

## The game

An alpha: a game of its own with the disc's moves, not a port of DOA3's engine. All 18 fighters with their 68 costumes, 21
arenas, the disc's music and sounds. VS CPU, VS PLAYER, PRACTICE, ARCADE (eight fights), and a gallery of every motion.

| | Keyboard |
| --- | --- |
| Punch, kick | U, I |
| Guard | J, or the guard button |
| Hold (counter) | J with a direction as the blow comes: up and back for high, back for middle, down and back for low (Genra has none) |
| Throw | K near the other one, also with directions |
| Sidestep | tap up or down |
| Jump | hold up |
| Run | forward twice |

Strings, command throws and special moves are the disc's own commands.

## From the disc, and not

- **From the disc**: each command and its motion; when a blow hits, with which limb, for how much, at which height, and what
  it does to the one hit, also in a counter, in the air or crouching; throws and holds with both sides' motions; the moves'
  own sounds and voices; each arena's floor, walls and starting place.
- **Estimated**: the life total, how long after a blow the next may start, jumps and falls, when a throw hurts, the camera,
  the computer's play, and which of the common sounds are for hits, guards and falls.
- **Left out**: falls from one part of a stage to the next, and with them the two places one only falls into (Lorelei's
  inside, Lost World's river); danger zones and breaking walls; tag battles; the scenes at wins; the swing of hair and
  clothes; spray, sparks and lens flares.

## The project

- `game/`: the game's logic (rules, menus, picture)
- `build_logic.sh`: builds the logic as WASM into `logic/` (not in git), which goes into the pak
- `src/`: the pak builder. [ok_doa3_converter](https://github.com/openkumite/ok_doa3_converter) reads the disc

`sh check.sh` runs every check. With `DOA3_DISC` (the disc image), `OK_DOA3_PAK` (a pak) and `OPENKUMITE` (the engine's
program), the tests use them too.
