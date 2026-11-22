use nbtx::{Compound, Value, ValueList};

use crate::error::{Error, Result};

const POSITION_LENGTH: usize = 3;
const COMPOUND_TAG: u8 = 10;
const EMPTY_NAME: [u8; 2] = [0, 0];
const FRAME: [u8; 3] = [COMPOUND_TAG, EMPTY_NAME[0], EMPTY_NAME[1]];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PaletteEntry {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub x: u8,
    pub y: u16,
    pub z: u8,
    pub state: u16,
    pub nbt: Option<Compound>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedListed {
    pub size: [u16; 3],
    pub palette: Vec<PaletteEntry>,
    pub blocks: Vec<Block>,
}

fn entry<'a>(compound: &'a Compound, key: &str) -> Option<&'a Value> {
    compound.get(key.as_bytes())
}

fn compounds(value: &Value) -> Option<&[Compound]> {
    match value {
        Value::List(ValueList::Compound(items)) => Some(items),
        _ => None,
    }
}

fn position(value: &Value) -> Option<[i32; POSITION_LENGTH]> {
    match value {
        Value::List(ValueList::Int(items)) => items.as_slice().try_into().ok(),
        _ => None,
    }
}

fn text(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

fn string(value: &Value) -> Option<String> {
    match value {
        Value::String(bytes) => text(bytes),
        _ => None,
    }
}

fn palette_entry(item: &Compound) -> Option<PaletteEntry> {
    let name = string(entry(item, "Name")?)?;
    let properties = match entry(item, "Properties") {
        Some(Value::Compound(map)) => {
            let properties: Vec<(String, String)> = map.iter().map(|(key, value)| Some((text(key)?, string(value)?))).collect::<Option<_>>()?;
            if properties.is_empty() {
                return None;
            }
            properties
        }
        Some(_) => return None,
        None => Vec::new(),
    };
    Some(PaletteEntry { name, properties })
}

fn block(item: &Compound, size: [u16; 3], palette_length: usize) -> Option<Block> {
    let [x, y, z] = position(entry(item, "pos")?)?;
    let Value::Int(state) = entry(item, "state")? else { return None };
    let nbt = match entry(item, "nbt") {
        Some(Value::Compound(compound)) => Some(compound.clone()),
        Some(_) => return None,
        None => None,
    };
    let inside = |value: i32, limit: u16| u16::try_from(value).ok().filter(|&value| value < limit);
    let state = u16::try_from(*state).ok().filter(|&state| usize::from(state) < palette_length)?;
    Some(Block {
        x: u8::try_from(inside(x, size[0])?).ok()?,
        y: inside(y, size[1])?,
        z: u8::try_from(inside(z, size[2])?).ok()?,
        state,
        nbt,
    })
}

pub fn parse_listed(bytes: &[u8]) -> Option<ParsedListed> {
    let mut remaining = bytes;
    let root: Value = nbtx::from_le_bytes(&mut remaining).ok()?;
    if !remaining.is_empty() {
        return None;
    }
    let root = root.as_compound()?;
    let size = position(entry(root, "size")?)?;
    let size = [u16::try_from(size[0]).ok()?, u16::try_from(size[1]).ok()?, u16::try_from(size[2]).ok()?];
    let palette: Vec<PaletteEntry> = compounds(entry(root, "palette")?)?.iter().map(palette_entry).collect::<Option<_>>()?;
    let blocks = compounds(entry(root, "blocks")?)?.iter().map(|item| block(item, size, palette.len())).collect::<Option<_>>()?;
    matches!(entry(root, "entities")?, Value::List(ValueList::End)).then_some(())?;
    Some(ParsedListed { size, palette, blocks })
}

fn int_list(values: [i32; POSITION_LENGTH]) -> Value {
    Value::List(ValueList::Int(values.to_vec()))
}

fn palette_compound(palette_entry: &PaletteEntry) -> Compound {
    let mut compound = Compound::new();
    compound.insert("Name".into(), Value::String(palette_entry.name.as_str().into()));
    if !palette_entry.properties.is_empty() {
        let properties = palette_entry.properties.iter().map(|(key, value)| (key.as_str().into(), Value::String(value.as_str().into())));
        compound.insert("Properties".into(), Value::Compound(properties.collect()));
    }
    compound
}

fn block_compound(block: &Block) -> Compound {
    let mut compound = Compound::new();
    compound.insert("pos".into(), int_list([i32::from(block.x), i32::from(block.y), i32::from(block.z)]));
    compound.insert("state".into(), Value::Int(i32::from(block.state)));
    if let Some(nbt) = &block.nbt {
        compound.insert("nbt".into(), Value::Compound(nbt.clone()));
    }
    compound
}

fn encode(value: &Value) -> Result<Vec<u8>> {
    nbtx::to_le_bytes(value).map_err(|error| Error::Nbt(error.to_string()))
}

pub fn write_listed(size: [u16; 3], palette: &[&PaletteEntry], blocks: &[Block]) -> Result<Vec<u8>> {
    let mut root = Compound::new();
    root.insert("size".into(), int_list(size.map(i32::from)));
    root.insert("palette".into(), Value::List(ValueList::Compound(palette.iter().map(|entry| palette_compound(entry)).collect())));
    root.insert("blocks".into(), Value::List(ValueList::Compound(blocks.iter().map(block_compound).collect())));
    root.insert("entities".into(), Value::List(ValueList::End));
    encode(&Value::Compound(root))
}

pub fn encode_block_entity(nbt: &Compound) -> Result<Vec<u8>> {
    let mut bytes = encode(&Value::Compound(nbt.clone()))?;
    bytes.drain(..FRAME.len());
    Ok(bytes)
}

pub fn decode_block_entity(body: &[u8]) -> Result<Compound> {
    let mut framed = Vec::with_capacity(FRAME.len() + body.len());
    framed.extend_from_slice(&FRAME);
    framed.extend_from_slice(body);
    let mut remaining = framed.as_slice();
    let value: Value = nbtx::from_le_bytes(&mut remaining).map_err(|error| Error::Nbt(error.to_string()))?;
    if !remaining.is_empty() {
        return Err(Error::Invalid("block entity has trailing bytes"));
    }
    match value {
        Value::Compound(compound) => Ok(compound),
        _ => Err(Error::Invalid("block entity is not a compound")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, properties: &[(&str, &str)]) -> PaletteEntry {
        PaletteEntry {
            name: name.to_owned(),
            properties: properties.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect(),
        }
    }

    fn chest_nbt() -> Compound {
        let mut compound = Compound::new();
        compound.insert("id".into(), Value::String("minecraft:chest".into()));
        compound.insert("selection_priority".into(), Value::Int(7));
        compound
    }

    fn plain(x: u8, y: u16, z: u8, state: u16) -> Block {
        Block { x, y, z, state, nbt: None }
    }

    fn written(size: [u16; 3], palette: &[PaletteEntry], blocks: &[Block]) -> Vec<u8> {
        write_listed(size, &palette.iter().collect::<Vec<_>>(), blocks).expect("writes")
    }

    #[test]
    fn a_listed_template_round_trips_through_the_writer_and_the_parser() {
        let palette = [
            entry("minecraft:stone", &[]),
            entry("minecraft:oak_stairs", &[("facing", "north"), ("half", "top")]),
            entry("minecraft:chest", &[]),
        ];
        let blocks = [
            plain(0, 0, 0, 0),
            plain(2, 1, 3, 1),
            Block {
                nbt: Some(chest_nbt()),
                ..plain(1, 2, 0, 2)
            },
        ];
        let bytes = written([3, 4, 5], &palette, &blocks);
        let parsed = parse_listed(&bytes).expect("parses");
        assert_eq!(parsed.size, [3, 4, 5]);
        assert_eq!(parsed.palette, palette);
        assert_eq!(parsed.blocks, blocks);
        assert_eq!(written(parsed.size, &parsed.palette, &parsed.blocks), bytes);
    }

    #[test]
    fn anything_that_is_not_the_expected_shape_is_refused() {
        assert!(parse_listed(&[]).is_none());
        assert!(parse_listed(&[10, 0, 0, 0]).is_none());
        let palette = [entry("minecraft:stone", &[])];
        assert!(parse_listed(&written([2, 2, 2], &palette, &[plain(9, 0, 0, 0)])).is_none());
        assert!(parse_listed(&written([2, 2, 2], &palette, &[plain(0, 0, 0, 4)])).is_none());
        let fine = written([2, 2, 2], &palette, &[]);
        assert!(parse_listed(&fine).is_some());
        let mut trailing = fine;
        trailing.push(0);
        assert!(parse_listed(&trailing).is_none());
    }

    #[test]
    fn a_block_entity_round_trips_through_its_stored_body() {
        let body = encode_block_entity(&chest_nbt()).expect("encodes");
        assert_eq!(body.last(), Some(&0));
        assert_eq!(decode_block_entity(&body).expect("decodes"), chest_nbt());
        assert!(decode_block_entity(&body[..body.len() - 1]).is_err());
        let mut trailing = body;
        trailing.push(0);
        assert!(decode_block_entity(&trailing).is_err());
    }
}
