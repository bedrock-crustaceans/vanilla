use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use crate::behavior_packs::layered_files;
use crate::json;

const WORLDGEN_FOLDER: &str = "worldgen";
const BIOMES_FOLDER: &str = "biomes";
const BIOME_SUFFIX: &str = ".biome.json";
const JSON_SUFFIX: &str = ".json";

fn wanted_folder(folder: &str) -> bool {
    folder == WORLDGEN_FOLDER || folder.starts_with("worldgen/") || folder == BIOMES_FOLDER
}

fn wanted(key: &str) -> bool {
    let mut parts = key.split('/');
    match (parts.next(), parts.next()) {
        (Some(WORLDGEN_FOLDER), Some("template_pools" | "structures" | "structure_sets" | "processors")) => key.ends_with(JSON_SUFFIX),
        (Some(BIOMES_FOLDER), Some(name)) => parts.next().is_none() && name.ends_with(BIOME_SUFFIX),
        _ => false,
    }
}

fn effective_documents(bds: &Path) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn Error>> {
    let mut documents = BTreeMap::new();
    for file in layered_files(bds, wanted_folder)? {
        let key = file.key();
        if wanted(&key) {
            let document = json::parse(&file.bytes).map_err(|error| format!("{key}: {error}"))?;
            documents.insert(key, json::render(&document)?.into_bytes());
        }
    }
    Ok(documents)
}

fn write(output: &Path, entry: &str, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let target = output.join(entry);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, bytes)?;
    Ok(())
}

pub fn extract(bds: &Path, output: &Path) -> Result<(), Box<dyn Error>> {
    let documents = effective_documents(bds)?;
    for folder in [WORLDGEN_FOLDER, BIOMES_FOLDER] {
        let path = output.join(folder);
        if path.is_dir() {
            fs::remove_dir_all(path)?;
        }
    }
    fs::create_dir_all(output)?;
    let mut bytes = 0;
    for (entry, content) in &documents {
        bytes += content.len();
        write(output, entry, content)?;
    }
    println!("{} worldgen and biome documents, {} bytes written to {}", documents.len(), bytes, output.display());
    Ok(())
}
