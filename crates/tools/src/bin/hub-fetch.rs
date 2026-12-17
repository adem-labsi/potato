//! Installs release binaries, verified against their published checksums.
use std::path::Path;
use std::process::exit;

use hub_tools::releases;

const USAGE: &str = "usage:
  hub-fetch artcraft <releases.txt> <dir>              ArtCraft CLIs, icons and web builds
  hub-fetch blender <dir>                              Blender (Linux x64)
  hub-fetch cli <claude|opencode|freebuff>[@version] <dir>   an agent CLI";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match args[..] {
        ["artcraft", list, out] => releases::artcraft(Path::new(list), Path::new(out)),
        ["blender", out] => releases::blender(Path::new(out)),
        ["cli", spec, dir] => releases::cli(spec, Path::new(dir)),
        _ => {
            eprintln!("{USAGE}");
            exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("hub-fetch: {e:#}");
        exit(1);
    }
}
