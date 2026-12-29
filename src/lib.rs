//! The CLI and OpenKumite's installable module share one disc-to-pak pipeline.
use anyhow::{Context, Result, ensure};
use ok_doa3_converter::pack;
use ok_pak_common::builder::{Game, Input, InputKind, Job, Out, Pak, PakBuilder, Part, Renamed, Sources};

const LOGIC: &[u8] = include_bytes!("../logic/doa3.wasm");
const MUSIC_BYTES: u64 = 512_000_000;

pub const GAME: Game = Game {
    id: pack::KIND,
    name: "Dead or Alive 3",
    version: env!("CARGO_PKG_VERSION"),
    data: 1,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: pack::KIND,
        name: "Dead or Alive 3",
        about: "Xbox, USA. Local fights with the disc's own moves, and a motion gallery.",
        choose: "Choose the Xbox disc image (.iso), or a .zip or .7z containing it.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 1_006_000_000,
        optional: &[Part { id: pack::OPTIONAL[0], name: "Music", bytes: MUSIC_BYTES }],
    }],
};

pub struct Doa3;

// Pak::take adds assets/ itself. Keep the converter's manifest separate from
// the engine manifest that Pak::new writes at the root.
fn destination(path: &str) -> Option<String> {
    match path {
        "manifest.json" => Some(path.to_owned()),
        _ => path.strip_prefix("assets/").map(str::to_owned),
    }
}

impl PakBuilder for Doa3 {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }

    fn logic(&self) -> &'static [u8] {
        LOGIC
    }

    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let source = from.get(game).context("the doa3 disc is missing")?;
        let skip: Vec<_> = source.skip.iter().map(String::as_str).collect();
        let disc = job.disc(from, game)?;
        let files = job.folder(game);
        let dest = Renamed { to: &files, name: &destination };
        (job.log)("[doa3] Converting the disc");
        pack::convert(&job.ctx(&dest), disc.data()?, &skip)?;
        (job.log)("[doa3] Writing the OpenKumite pak");
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&files)?;
        pak.finish()
    }
}
