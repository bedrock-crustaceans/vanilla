use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use bedrock_vanilla_codec::{encode_tables, encode_templates};

const STRUCTURES: &str = "structures";
const NOT_EMBEDDED: [&str; 2] = [STRUCTURES, "blocks"];

fn collect(folder: &Path, prefix: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), Box<dyn Error>> {
    let mut children: Vec<PathBuf> = fs::read_dir(folder)?.map(|child| child.map(|child| child.path())).collect::<Result<_, _>>()?;
    children.sort();
    for path in children {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or("a file name is not utf-8")?.to_owned();
        let key = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if path.is_dir() {
            collect(&path, &key, files)?;
        } else {
            files.push((key, fs::read(&path)?));
        }
    }
    Ok(())
}

pub fn pack(root: &Path) -> Result<(), Box<dyn Error>> {
    let data = root.join("data");
    let output = root.join("pack");
    fs::create_dir_all(&output)?;
    let mut tables = Vec::new();
    for folder in fs::read_dir(&data)? {
        let folder = folder?.path();
        let name = folder.file_name().and_then(|name| name.to_str()).ok_or("a folder name is not utf-8")?.to_owned();
        if folder.is_dir() && !NOT_EMBEDDED.contains(&name.as_str()) {
            collect(&folder, &name, &mut tables)?;
        }
    }
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let raw: usize = tables.iter().map(|(_, bytes)| bytes.len()).sum();
    let packed = encode_tables(&tables)?;
    fs::write(output.join("tables.br"), &packed)?;
    println!("tables.br: {} files, {raw} bytes to {} bytes", tables.len(), packed.len());

    let mut templates = Vec::new();
    collect(&data.join(STRUCTURES), "", &mut templates)?;
    templates.sort_by(|a, b| a.0.cmp(&b.0));
    let raw: usize = templates.iter().map(|(_, bytes)| bytes.len()).sum();
    let packed = encode_templates(&templates)?;
    fs::write(output.join("templates.br"), &packed)?;
    println!("templates.br: {} files, {raw} bytes to {} bytes", templates.len(), packed.len());
    Ok(())
}
