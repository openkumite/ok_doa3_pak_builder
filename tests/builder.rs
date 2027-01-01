//! No image or game data is required by CI. Set DOA3_DISC to test the real pipeline.
use anyhow::Result;
use kumite_pak::Pak;
use ok_doa3_pak_builder::{Doa3, GAME};
use ok_pak_common::builder::{Files, InputKind, PakBuilder, Source, Sources};
use ok_pak_common::cli::build_file;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::BufReader,
    path::Path,
    sync::atomic::AtomicU64,
};

fn build(id: &str, path: Option<&Path>, dest: &Path, stop: bool, skip: &[&str]) -> Result<()> {
    let mut from = Sources::new();
    if let Some(path) = path {
        let files = Files::at(path, InputKind::Image)?;
        from.insert(GAME.id.into(), Source { files, skip: skip.iter().map(|s| s.to_string()).collect() });
    }
    build_file(&Doa3, id, &from, dest, &|_| {}, &|| stop, &AtomicU64::default())
}

#[test]
fn describes_the_disc_and_embeds_the_game() {
    let [game] = Doa3.games() else { panic!("expected a single game") };
    let [disc] = game.inputs else { panic!("expected one image") };
    assert_eq!((game.id, game.data, game.version), ("doa3", 6, env!("CARGO_PKG_VERSION")));
    assert_eq!((disc.id, disc.required, disc.kind), ("doa3", true, InputKind::Image));
    assert_eq!(disc.optional.iter().map(|o| o.id).collect::<Vec<_>>(), ["music", "movies"]);
    let wasm = Doa3.logic();
    assert!(wasm.starts_with(b"\0asm"));
    for export in ["kumite_api", "kumite_start", "kumite_tick", "kumite_draw"] {
        assert!(wasm.windows(export.len()).any(|w| w == export.as_bytes()), "missing {export}");
    }
}

#[test]
fn failure_and_cancellation_are_atomic() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("test.pak");
    let bad = tmp.path().join("other.iso");
    let cue = tmp.path().join("other.cue");
    fs::write(&out, b"good")?;
    fs::write(&bad, vec![0; 2048 * 64])?;
    fs::write(tmp.path().join("other.bin"), vec![0; 2352 * 64])?;
    fs::write(&cue, "FILE \"other.bin\" BINARY\n TRACK 01 MODE1/2352\n INDEX 01 00:00:00\n")?;
    for (id, source, stop, skip, msg) in [
        ("other", None, false, &[][..], "no game"),
        ("doa3", None, false, &[], "disc is missing"),
        ("doa3", Some(bad.as_path()), true, &[], "cancelled"),
        ("doa3", Some(&cue), false, &["bogus"], "cannot leave out"),
        ("doa3", Some(&bad), false, &[], "not a disc image"),
    ] {
        let err = build(id, source, &out, stop, skip).unwrap_err();
        assert!(format!("{err:#}").contains(msg), "{err:#}");
        assert_eq!(fs::read(&out)?, b"good");
        assert!(!out.with_extension("work").exists() && !out.with_extension("part").exists());
    }
    Ok(())
}

const MOVIES: &str = "assets/doa3/movies/";
fn verify(path: &Path, music: bool) -> Result<()> {
    let mut pak = Pak::open(BufReader::new(File::open(path)?))?;
    pak.verify()?;
    assert_eq!(pak.manifest().id, GAME.id);
    assert_eq!(pak.manifest().version, GAME.version);
    assert_eq!(pak.manifest().data, GAME.data);
    assert_eq!(pak.logic()?, Doa3.logic());
    let index: Value = serde_json::from_slice(&pak.read("assets/manifest.json")?)?;
    assert_eq!(index["pack"], GAME.id);
    assert_eq!(index["format"], ok_doa3_converter::pack::FORMAT);
    assert_eq!(index["source"]["release"], "USA");
    for (key, count) in [("arenas", 27), ("fighters", 18), ("music", if music { 25 } else { 0 })] {
        assert_eq!(index[key].as_array().unwrap().len(), count, "{key}");
    }
    let mut paths = HashSet::new();
    fn collect(v: &Value, paths: &mut HashSet<String>) {
        match v {
            Value::Array(list) => list.iter().for_each(|x| collect(x, paths)),
            Value::Object(map) => map.values().for_each(|x| collect(x, paths)),
            Value::String(path) if path.starts_with("doa3/") => {
                paths.insert(format!("assets/{path}"));
            }
            _ => {}
        }
    }
    collect(&index, &mut paths);
    // (a movie is named by the start of its files' names)
    for film in paths.extract_if(|p| p.starts_with(MOVIES)) {
        assert!(pak.size(&format!("{film}.pictures")).is_some_and(|n| n > 100), "{film}");
    }
    for path in &paths {
        // these start with numbers: how many motions, how high the floor is
        if [".mot", ".floor", ".blind"].iter().any(|end| path.ends_with(end)) {
            assert!(pak.size(path).is_some_and(|n| n > 100), "{path}");
            continue;
        }
        let magic = match path.rsplit('.').next().unwrap() {
            "glb" => b"glTF",
            "png" => b"\x89PNG",
            "flac" => b"fLaC",
            _ => panic!("unexpected resource {path}"),
        };
        assert_eq!(pak.read_part(path, 0, 4)?, magic, "{path}");
    }
    // the motions name sounds by number, not by file
    paths.extend(pak.names()?.into_iter().filter(|n| n.starts_with("assets/doa3/sounds/") || n.starts_with(MOVIES)));
    assert!(paths.len() > 500, "{} files", paths.len());
    paths.extend(["manifest.json".into(), "logic.wasm".into(), "assets/manifest.json".into()]);
    let names = pak.names()?.into_iter().collect::<HashSet<_>>();
    let odd = names.symmetric_difference(&paths).collect::<Vec<_>>();
    assert!(odd.is_empty(), "only in the pak or only in its list: {odd:?}");
    Ok(())
}

#[test]
fn optional_disc_builds() -> Result<()> {
    let Some(disc) = std::env::var_os("DOA3_DISC") else { return Ok(()) };
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("doa3.pak");
    for skip in [&["music"][..], &[]] {
        build(GAME.id, Some(Path::new(&disc)), &out, false, skip)?;
        verify(&out, skip.is_empty())?;
    }
    Ok(())
}

#[test]
fn local_pak() -> Result<()> {
    if let Some(path) = std::env::var_os("OK_DOA3_PAK") {
        let pak = Pak::open(BufReader::new(File::open(&path)?))?;
        let music = pak.names()?.iter().any(|n| n.starts_with("assets/doa3/music/"));
        verify(Path::new(&path), music)?;
    }
    Ok(())
}

/// Pass the actual engine and a local pak to exercise the WebAssembly game
/// boundary, input translation, file services, GPU resources and overlays.
#[test]
fn render_in_openkumite() -> Result<()> {
    let (Some(engine), Some(pak)) = (std::env::var_os("OPENKUMITE"), std::env::var_os("OK_DOA3_PAK")) else {
        return Ok(());
    };
    let tmp = tempfile::tempdir()?;
    let mut pictures = HashSet::new();
    for (screen, ticks, pads) in [
        ("menu", "5", "0"),
        ("select", "10", "256"),
        ("battle", "137", "8,0,1"),
        ("pause", "202", "8,0,1,256"),
        ("gallery", "200", "16,256,0,256"),
    ] {
        let file = tmp.path().join(format!("{screen}.png"));
        let result = std::process::Command::new(&engine)
            .arg(&pak)
            .args(["--size", "960x540", "--frames", ticks, "--pads", pads, "--shot"])
            .arg(&file)
            .env("OPENKUMITE_SAVE_DIR", tmp.path())
            .output()?;
        assert!(result.status.success(), "{screen}: {}", String::from_utf8_lossy(&result.stderr));
        let bytes = fs::read(file)?;
        assert!(bytes.starts_with(b"\x89PNG") && bytes.len() > 20_000, "empty {screen}");
        assert!(pictures.insert(bytes), "unchanged {screen}");
    }
    Ok(())
}
