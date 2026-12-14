use std::sync::OnceLock;

use bedrock_vanilla_codec::decode_tables;
pub use bedrock_vanilla_codec::{Block, Entry, Listed, PaletteEntry, TemplatePack};

pub type Table = &'static [(&'static str, &'static [u8])];

static TABLES_PACK: &[u8] = include_bytes!("../pack/tables.br");
static TEMPLATES_PACK: &[u8] = include_bytes!("../pack/templates.br");

fn folders() -> &'static [(&'static str, Table)] {
    static FOLDERS: OnceLock<Vec<(&'static str, Table)>> = OnceLock::new();
    FOLDERS.get_or_init(|| {
        let layout = decode_tables(TABLES_PACK).expect("the table pack is valid");
        let entries = layout.entries().to_vec();
        let buffer: &'static [u8] = Box::leak(layout.into_buffer().into_boxed_slice());
        let rows: Vec<(&'static str, &'static [u8])> = entries
            .iter()
            .map(|entry| {
                (
                    std::str::from_utf8(&buffer[entry.name.clone()]).expect("names are checked when the pack is decoded"),
                    &buffer[entry.data.clone()],
                )
            })
            .collect();
        let rows: &'static [(&'static str, &'static [u8])] = Box::leak(rows.into_boxed_slice());
        let mut folders = Vec::new();
        let mut start = 0;
        while start < rows.len() {
            let folder = rows[start].0.split('/').next().unwrap_or_default();
            let length = rows[start..].iter().take_while(|(name, _)| name.split('/').next() == Some(folder)).count();
            folders.push((folder, &rows[start..start + length]));
            start += length;
        }
        folders
    })
}

pub fn table(folder: &str) -> Table {
    folders().iter().find(|(name, _)| *name == folder).map_or(&[], |(_, table)| *table)
}

pub fn biomes() -> Table {
    table("biomes")
}

pub fn climate() -> Table {
    table("climate")
}

pub fn features() -> Table {
    table("features")
}

pub fn feature_rules() -> Table {
    table("feature_rules")
}

pub fn ids() -> Table {
    table("ids")
}

pub fn jigsaw() -> Table {
    table("jigsaw")
}

pub fn worldgen() -> Table {
    table("worldgen")
}

pub fn structures() -> &'static TemplatePack {
    static STRUCTURES: OnceLock<TemplatePack> = OnceLock::new();
    STRUCTURES.get_or_init(|| TemplatePack::open(TEMPLATES_PACK).expect("the template pack is valid"))
}

pub fn get(table: Table, key: &str) -> Option<&'static [u8]> {
    let index = table.binary_search_by_key(&key, |(name, _)| name).ok()?;
    Some(table[index].1)
}

pub fn text(table: Table, key: &str) -> Option<&'static str> {
    std::str::from_utf8(get(table, key)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    const FOLDERS: [&str; 7] = ["biomes", "climate", "feature_rules", "features", "ids", "jigsaw", "worldgen"];

    fn loose(folder: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) {
        let mut children: Vec<PathBuf> = fs::read_dir(folder).expect("a readable folder").map(|child| child.expect("an entry").path()).collect();
        children.sort();
        for path in children {
            let name = path.file_name().and_then(|name| name.to_str()).expect("a utf-8 name").to_owned();
            let key = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if path.is_dir() {
                loose(&path, &key, files);
            } else {
                files.push((key, path));
            }
        }
    }

    #[test]
    fn every_folder_is_embedded() {
        for folder in FOLDERS {
            assert!(!table(folder).is_empty(), "{folder}");
        }
        assert!(table("blocks").is_empty());
        assert!(table("structures").is_empty());
        assert!(!structures().names().is_empty());
    }

    #[test]
    fn keys_carry_their_folder_and_are_sorted() {
        for folder in FOLDERS {
            let prefix = format!("{folder}/");
            let rows = table(folder);
            assert!(rows.iter().all(|(name, _)| name.starts_with(&prefix)));
            assert!(rows.windows(2).all(|pair| pair[0].0 < pair[1].0));
            assert!(rows.iter().all(|(name, bytes)| !name.starts_with('/') && !name.contains('\u{5c}') && !bytes.is_empty()));
        }
    }

    #[test]
    fn documents_are_json_objects() {
        for folder in ["climate", "features", "feature_rules", "jigsaw"] {
            for (name, bytes) in table(folder) {
                let first = bytes.iter().find(|byte| !byte.is_ascii_whitespace());
                assert_eq!(first, Some(&b'{'), "{name}");
            }
        }
    }

    #[test]
    fn lookups_find_keys_and_miss_others() {
        assert!(text(features(), "features/amethyst_geode_feature.json").is_some());
        assert!(get(jigsaw(), "jigsaw/village.json").is_some());
        assert!(get(features(), "features/none.json").is_none());
        assert!(get(features(), "geode_feature.json").is_none());
        assert!(structures().get("village/plains/houses/plains_small_house_1.bin").is_some());
        assert!(structures().get("village/none.bin").is_none());
    }

    #[test]
    fn the_packs_match_the_loose_data() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        assert!(data.is_dir(), "{} is missing: the pack check needs the loose data of a git checkout", data.display());
        for folder in FOLDERS {
            let mut files = Vec::new();
            loose(&data.join(folder), folder, &mut files);
            let rows = table(folder);
            assert_eq!(rows.len(), files.len(), "{folder}: the pack is out of date, run `cargo xtask pack`");
            for (key, path) in files {
                assert_eq!(
                    get(rows, &key),
                    Some(fs::read(path).expect("a readable file").as_slice()),
                    "{key}: the pack is out of date, run `cargo xtask pack`"
                );
            }
        }
        let mut files = Vec::new();
        loose(&data.join("structures"), "", &mut files);
        assert_eq!(structures().names().len(), files.len(), "structures: the pack is out of date, run `cargo xtask pack`");
        for (key, path) in files {
            let entry = structures().get(&key).expect("a packed template").expect("decodes");
            assert!(
                entry.to_bytes().expect("a template that encodes") == fs::read(path).expect("a readable file"),
                "{key}: the pack is out of date, run `cargo xtask pack`"
            );
        }
    }
}
