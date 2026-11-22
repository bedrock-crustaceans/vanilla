use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

const ARCHIVES_DIRECTORY: &str = "__brarchive";
const ARCHIVE_EXTENSION: &str = "brarchive";
const JSON_EXTENSION: &str = "json";
const VANILLA_PACK: &str = "vanilla";
const DEFINITIONS_DIRECTORY: &str = "definitions";

pub struct PackFile {
    pub folder: String,
    pub name: String,
    pub bytes: Vec<u8>,
}

impl PackFile {
    pub fn key(&self) -> String {
        format!("{}/{}", self.folder, self.name)
    }
}

fn pack_version(pack: &str) -> Vec<i64> {
    if pack == VANILLA_PACK {
        return vec![0];
    }
    pack.split('_')
        .nth(1)
        .expect("versioned pack")
        .split('.')
        .map(|part| part.parse().expect("pack version number"))
        .collect()
}

fn pack_names(packs: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = fs::read_dir(packs)?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name == VANILLA_PACK || name.starts_with("vanilla_"))
        .collect::<Vec<_>>();
    names.sort_by_key(|pack| pack_version(pack));
    Ok(names)
}

fn sorted_children(folder: &Path) -> Result<Vec<std::path::PathBuf>, Box<dyn Error>> {
    let mut paths: Vec<_> = fs::read_dir(folder)?.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    Ok(paths)
}

fn relative(base: &Path, path: &Path) -> Result<String, Box<dyn Error>> {
    Ok(path.strip_prefix(base)?.to_string_lossy().replace('\\', "/"))
}

fn read_archives(base: &Path, folder: &Path, wanted: &impl Fn(&str) -> bool, files: &mut Vec<PackFile>) -> Result<(), Box<dyn Error>> {
    for path in sorted_children(folder)? {
        if path.is_dir() {
            read_archives(base, &path, wanted, files)?;
            continue;
        }
        if path.extension().is_none_or(|extension| extension != ARCHIVE_EXTENSION) {
            continue;
        }
        let archive_folder = relative(base, &path.with_extension(""))?;
        if !wanted(&archive_folder) {
            continue;
        }
        let entries: BTreeMap<String, Vec<u8>> = brarchive::deserialize(&fs::read(&path)?).map_err(|error| format!("{}: {error}", path.display()))?;
        for (name, bytes) in entries {
            files.push(PackFile {
                folder: archive_folder.clone(),
                name,
                bytes,
            });
        }
    }
    Ok(())
}

fn read_loose(base: &Path, folder: &Path, wanted: &impl Fn(&str) -> bool, files: &mut Vec<PackFile>) -> Result<(), Box<dyn Error>> {
    for path in sorted_children(folder)? {
        if path.is_dir() {
            if path.file_name().is_none_or(|name| name != ARCHIVES_DIRECTORY) {
                read_loose(base, &path, wanted, files)?;
            }
            continue;
        }
        let Some(parent) = path.parent() else {
            continue;
        };
        let loose_folder = relative(base, parent)?;
        if path.extension().is_some_and(|extension| extension == JSON_EXTENSION) && wanted(&loose_folder) {
            files.push(PackFile {
                folder: loose_folder,
                name: path.file_name().expect("a file has a name").to_string_lossy().into_owned(),
                bytes: fs::read(&path)?,
            });
        }
    }
    Ok(())
}

pub fn layered_files(bds: &Path, wanted: impl Fn(&str) -> bool) -> Result<Vec<PackFile>, Box<dyn Error>> {
    let packs = bds.join("behavior_packs");
    let mut files = Vec::new();
    for pack in pack_names(&packs)? {
        let root = packs.join(&pack);
        let archives = root.join(ARCHIVES_DIRECTORY);
        if archives.is_dir() {
            read_archives(&archives, &archives, &wanted, &mut files)?;
        }
        read_loose(&root, &root, &wanted, &mut files)?;
    }
    Ok(files)
}

pub fn definition_files(bds: &Path, folder: &str) -> Result<Vec<PackFile>, Box<dyn Error>> {
    let path = bds.join(DEFINITIONS_DIRECTORY).join(folder);
    if !path.is_dir() {
        return Ok(Vec::new());
    }
    sorted_children(&path)?
        .into_iter()
        .filter(|path| path.is_file())
        .map(|path| {
            Ok(PackFile {
                folder: folder.to_owned(),
                name: path.file_name().expect("a file has a name").to_string_lossy().into_owned(),
                bytes: fs::read(&path)?,
            })
        })
        .collect()
}
