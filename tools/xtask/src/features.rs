use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use facet_value::Value;

use crate::behavior_packs::{definition_files, layered_files};
use crate::json;

const KINDS: [&str; 2] = ["feature_rules", "features"];

fn collect(bds: &Path, kind: &str) -> Result<BTreeMap<String, Value>, Box<dyn Error>> {
    let mut layered: BTreeMap<String, Value> = BTreeMap::new();
    let files = definition_files(bds, kind)?.into_iter().chain(layered_files(bds, |folder| folder == kind)?);
    for file in files {
        let document = json::parse(&file.bytes)?;
        layered.insert(identifier_of(&document)?, document);
    }
    Ok(layered)
}

pub fn features(bds: &Path, data: &Path) -> Result<(), Box<dyn Error>> {
    for kind in KINDS {
        let merged = collect(bds, kind)?;
        let folder = data.join(kind);
        if folder.is_dir() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir_all(&folder)?;
        for (identifier, document) in &merged {
            let name = identifier.rsplit(':').next().ok_or("empty identifier")?;
            fs::write(folder.join(format!("{name}.json")), json::render(document)?)?;
        }
        println!("{kind} {}", merged.len());
    }
    Ok(())
}

fn identifier_of(document: &Value) -> Result<String, Box<dyn Error>> {
    let object = document.as_object().ok_or("document is not an object")?;
    let body = object.iter().find(|(key, _)| key.as_str().starts_with("minecraft:")).ok_or("no minecraft: body")?.1;
    let description = body.as_object().and_then(|body| body.get("description")).and_then(Value::as_object);
    let identifier = description.and_then(|description| description.get("identifier")).and_then(Value::as_string);
    Ok(identifier.ok_or("no identifier")?.as_str().to_owned())
}
