mod behavior_packs;
mod extract;
mod families;
mod features;
mod jigsaw;
mod json;
mod pack_data;

use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};

const BDS_VERSION: &str = include_str!("../../../BDS_VERSION");
const DATA_VARIABLE: &str = "BEDROCK_DATA_DIR";

const USAGE: &str = "usage: cargo xtask <command>

commands:
  pack [data dir]                                      pack data/ into pack/tables.br and pack/templates.br (run after every change to data/)
  extract <bds dir> [data dir]                         write data/biomes and data/worldgen
  features <bds dir> [data dir]                        write data/features/<name>.json and data/feature_rules/<name>.json
  bds <bds dir> [data dir]                             run extract and features
  jigsaw <dump dir> [data dir]                         convert the BDS pool dumps into data/jigsaw/<family>.json and patch the
                                                       pool aliases of data/jigsaw/trial_chambers_structure.json

The data dir is the root of the data repository (the folder that holds data/). It defaults to the
BEDROCK_DATA_DIR environment variable, then to the repository this crate is in. The BDS dir is a Bedrock Dedicated Server folder.";

fn required(arguments: &[String], index: usize, what: &str) -> Result<PathBuf, Box<dyn Error>> {
    arguments.get(index).map(PathBuf::from).ok_or_else(|| format!("missing {what}").into())
}

fn repository(arguments: &[String], index: usize) -> PathBuf {
    match arguments.get(index) {
        Some(path) => PathBuf::from(path),
        None => env::var_os(DATA_VARIABLE).map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), PathBuf::from),
    }
}

fn vanilla_data(arguments: &[String], index: usize) -> PathBuf {
    repository(arguments, index).join("data")
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("pack") => pack_data::pack(&repository(&arguments, 1)),
        Some("extract") => extract::extract(&required(&arguments, 1, "BDS dir")?, &vanilla_data(&arguments, 2)),
        Some("features") => features::features(&required(&arguments, 1, "BDS dir")?, &vanilla_data(&arguments, 2)),
        Some("bds") => {
            let (bds, data) = (required(&arguments, 1, "BDS dir")?, vanilla_data(&arguments, 2));
            extract::extract(&bds, &data)?;
            features::features(&bds, &data)
        }
        Some("jigsaw") => jigsaw::jigsaw(&required(&arguments, 1, "dump dir")?, &vanilla_data(&arguments, 2).join("jigsaw")),
        Some("--help" | "-h" | "help") => {
            println!(
                "{USAGE}

data is from BDS {}",
                BDS_VERSION.trim()
            );
            Ok(())
        }
        _ => {
            eprintln!(
                "{USAGE}

data is from BDS {}",
                BDS_VERSION.trim()
            );
            std::process::exit(2);
        }
    }
}
