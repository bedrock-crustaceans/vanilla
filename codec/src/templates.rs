use std::collections::HashMap;

use crate::compress::{compress, decompress};
use crate::error::{Error, Result};
use crate::listed::{Block, PaletteEntry, decode_block_entity, encode_block_entity, parse_listed, write_listed};
use crate::varint::{Reader, unzigzag, write, write_text, zigzag};

const MAGIC: &[u8; 4] = b"BVT1";
const LISTED: u8 = 0;
const RAW: u8 = 1;
const LISTED_SUFFIX: &str = ".bin";
const SECTIONS: usize = 6;
const PALETTE: usize = 0;
const POSITIONS: usize = 1;
const STATES: usize = 2;
const NBT_INDEX: usize = 3;
const NBT: usize = 4;
const RAW_BYTES: usize = 5;

#[derive(Default)]
struct Interner {
    ids: HashMap<String, u32>,
    strings: Vec<String>,
}

impl Interner {
    fn id(&mut self, text: &str) -> u32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.ids.insert(text.to_owned(), id);
        self.strings.push(text.to_owned());
        id
    }
}

type HeaderRow = (u8, [u16; 3], usize, usize, usize, [usize; SECTIONS]);

struct Header {
    kind: u8,
    size: [u16; 3],
    palette_length: usize,
    block_count: usize,
    nbt_count: usize,
    lengths: [usize; SECTIONS],
    offsets: [usize; SECTIONS],
}

pub enum Entry<'a> {
    Listed(Listed<'a>),
    Raw(&'a [u8]),
}

pub struct Listed<'a> {
    pub size: [u16; 3],
    pub palette: Vec<&'a PaletteEntry>,
    pub blocks: Vec<Block>,
}

impl Entry<'_> {
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        match self {
            Self::Listed(listed) => write_listed(listed.size, &listed.palette, &listed.blocks),
            Self::Raw(bytes) => Ok(bytes.to_vec()),
        }
    }
}

pub struct TemplatePack {
    data: Vec<u8>,
    entries: Vec<PaletteEntry>,
    names: Vec<String>,
    headers: Vec<Header>,
    starts: [usize; SECTIONS],
}

fn canonical(bytes: &[u8]) -> Option<crate::listed::ParsedListed> {
    let parsed = parse_listed(bytes)?;
    let palette: Vec<&PaletteEntry> = parsed.palette.iter().collect();
    (write_listed(parsed.size, &palette, &parsed.blocks).ok()? == bytes).then_some(parsed)
}

pub fn encode_templates(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    if files.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(Error::Invalid("template names must be sorted and unique"));
    }
    let mut strings = Interner::default();
    let mut entry_ids: HashMap<PaletteEntry, u32> = HashMap::new();
    let mut entries: Vec<PaletteEntry> = Vec::new();
    let mut sections: [Vec<u8>; SECTIONS] = Default::default();
    let mut headers: Vec<HeaderRow> = Vec::new();
    for (name, bytes) in files {
        let listed = if name.ends_with(LISTED_SUFFIX) { canonical(bytes) } else { None };
        let before: [usize; SECTIONS] = std::array::from_fn(|section| sections[section].len());
        let Some(listed) = listed else {
            sections[RAW_BYTES].extend_from_slice(bytes);
            headers.push((RAW, [0u16; 3], 0, 0, 0, std::array::from_fn(|section| sections[section].len() - before[section])));
            continue;
        };
        for entry in &listed.palette {
            let id = *entry_ids.entry(entry.clone()).or_insert_with(|| {
                entries.push(entry.clone());
                strings.id(&entry.name);
                for (key, value) in &entry.properties {
                    strings.id(key);
                    strings.id(value);
                }
                (entries.len() - 1) as u32
            });
            write(&mut sections[PALETTE], u64::from(id));
        }
        let [width, _, depth] = listed.size.map(i64::from);
        let mut previous = 0i64;
        let mut previous_nbt = 0usize;
        let mut nbt_count = 0;
        for (index, block) in listed.blocks.iter().enumerate() {
            let linear = (i64::from(block.y) * depth + i64::from(block.z)) * width + i64::from(block.x);
            write(&mut sections[POSITIONS], zigzag(linear - previous));
            previous = linear;
            write(&mut sections[STATES], u64::from(block.state));
            if let Some(nbt) = &block.nbt {
                let body = encode_block_entity(nbt)?;
                write(&mut sections[NBT_INDEX], (index - previous_nbt) as u64);
                previous_nbt = index;
                write(&mut sections[NBT], body.len() as u64);
                sections[NBT].extend_from_slice(&body);
                nbt_count += 1;
            }
        }
        let lengths = std::array::from_fn(|section| sections[section].len() - before[section]);
        headers.push((LISTED, listed.size, listed.palette.len(), listed.blocks.len(), nbt_count, lengths));
    }
    let mut out = MAGIC.to_vec();
    write(&mut out, strings.strings.len() as u64);
    for text in &strings.strings {
        write_text(&mut out, text);
    }
    write(&mut out, entries.len() as u64);
    for entry in &entries {
        write(&mut out, u64::from(strings.ids[&entry.name]));
        write(&mut out, entry.properties.len() as u64);
        for (key, value) in &entry.properties {
            write(&mut out, u64::from(strings.ids[key]));
            write(&mut out, u64::from(strings.ids[value]));
        }
    }
    write(&mut out, files.len() as u64);
    for (name, _) in files {
        write_text(&mut out, name);
    }
    for (kind, size, palette_length, block_count, nbt_count, lengths) in &headers {
        out.push(*kind);
        for axis in size {
            write(&mut out, u64::from(*axis));
        }
        write(&mut out, *palette_length as u64);
        write(&mut out, *block_count as u64);
        write(&mut out, *nbt_count as u64);
        for length in lengths {
            write(&mut out, *length as u64);
        }
    }
    for section in &sections {
        out.extend_from_slice(section);
    }
    let packed = compress(&out)?;
    let pack = TemplatePack::open(&packed)?;
    for (name, bytes) in files {
        let decoded = pack.get(name).ok_or_else(|| Error::Mismatch(name.clone()))??;
        if decoded.to_bytes()? != *bytes {
            return Err(Error::Mismatch(name.clone()));
        }
    }
    Ok(packed)
}

impl TemplatePack {
    pub fn open(compressed: &[u8]) -> Result<Self> {
        let data = decompress(compressed)?;
        let mut reader = Reader::new(&data);
        if reader.bytes(MAGIC.len())? != MAGIC {
            return Err(Error::Invalid("not a template pack"));
        }
        let mut strings = Vec::new();
        for _ in 0..reader.count()? {
            strings.push(reader.text()?.to_owned());
        }
        let text = |id: usize| strings.get(id).cloned().ok_or(Error::Invalid("string id out of range"));
        let mut entries = Vec::new();
        for _ in 0..reader.count()? {
            let name = text(reader.usize()?)?;
            let mut properties = Vec::new();
            for _ in 0..reader.count()? {
                properties.push((text(reader.usize()?)?, text(reader.usize()?)?));
            }
            entries.push(PaletteEntry { name, properties });
        }
        let count = reader.count()?;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            names.push(reader.text()?.to_owned());
        }
        let mut headers = Vec::with_capacity(count);
        let mut totals = [0usize; SECTIONS];
        for _ in 0..count {
            let kind = *reader.bytes(1)?.first().ok_or(Error::Truncated)?;
            if kind != LISTED && kind != RAW {
                return Err(Error::Invalid("unknown template kind"));
            }
            let mut size = [0u16; 3];
            for axis in &mut size {
                *axis = u16::try_from(reader.varint()?).map_err(|_| Error::Invalid("template size"))?;
            }
            let palette_length = reader.usize()?;
            let block_count = reader.usize()?;
            let nbt_count = reader.usize()?;
            let mut lengths = [0usize; SECTIONS];
            for length in &mut lengths {
                *length = reader.usize()?;
            }
            let offsets = totals;
            for (total, length) in totals.iter_mut().zip(lengths) {
                *total = total.checked_add(length).ok_or(Error::Truncated)?;
            }
            headers.push(Header {
                kind,
                size,
                palette_length,
                block_count,
                nbt_count,
                lengths,
                offsets,
            });
        }
        let mut starts = [0usize; SECTIONS];
        let mut cursor = reader.position();
        for (start, total) in starts.iter_mut().zip(totals) {
            *start = cursor;
            cursor = cursor.checked_add(total).ok_or(Error::Truncated)?;
        }
        if cursor != data.len() {
            return Err(Error::Invalid("section lengths do not match the data"));
        }
        Ok(Self {
            data,
            entries,
            names,
            headers,
            starts,
        })
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn get(&self, name: &str) -> Option<Result<Entry<'_>>> {
        let index = self.names.binary_search_by(|candidate| candidate.as_str().cmp(name)).ok()?;
        Some(self.decode(index))
    }

    fn slice(&self, header: &Header, section: usize) -> Result<&[u8]> {
        let start = self.starts[section].checked_add(header.offsets[section]).ok_or(Error::Truncated)?;
        let end = start.checked_add(header.lengths[section]).ok_or(Error::Truncated)?;
        self.data.get(start..end).ok_or(Error::Truncated)
    }

    pub fn decode(&self, index: usize) -> Result<Entry<'_>> {
        let header = self.headers.get(index).ok_or(Error::Invalid("template index out of range"))?;
        if header.kind == RAW {
            return Ok(Entry::Raw(self.slice(header, RAW_BYTES)?));
        }
        let mut palette_reader = Reader::new(self.slice(header, PALETTE)?);
        if header.palette_length > palette_reader.remaining() {
            return Err(Error::Truncated);
        }
        let mut palette = Vec::with_capacity(header.palette_length);
        for _ in 0..header.palette_length {
            palette.push(self.entries.get(palette_reader.usize()?).ok_or(Error::Invalid("palette id out of range"))?);
        }
        let [width, height, depth] = header.size.map(usize::from);
        if header.block_count > 0 && (width == 0 || height == 0 || depth == 0) {
            return Err(Error::Invalid("blocks in an empty template"));
        }
        let mut positions = Reader::new(self.slice(header, POSITIONS)?);
        let mut states = Reader::new(self.slice(header, STATES)?);
        if header.block_count > positions.remaining() || header.block_count > states.remaining() {
            return Err(Error::Truncated);
        }
        let mut nbt_index = Reader::new(self.slice(header, NBT_INDEX)?);
        let mut nbt = Reader::new(self.slice(header, NBT)?);
        let mut next_nbt = if header.nbt_count > 0 { Some(nbt_index.usize()?) } else { None };
        let mut remaining_nbt = header.nbt_count;
        let mut blocks = Vec::with_capacity(header.block_count);
        let mut linear = 0i64;
        for index in 0..header.block_count {
            linear = linear.checked_add(unzigzag(positions.varint()?)).ok_or(Error::Invalid("block position overflows"))?;
            let position = usize::try_from(linear).map_err(|_| Error::Invalid("negative block position"))?;
            let x = position % width;
            let rest = position / width;
            let z = rest % depth;
            let y = rest / depth;
            if y >= height {
                return Err(Error::Invalid("block outside the template"));
            }
            let state = u16::try_from(states.varint()?).map_err(|_| Error::Invalid("state does not fit"))?;
            if usize::from(state) >= palette.len() {
                return Err(Error::Invalid("state outside the palette"));
            }
            let attached = if next_nbt == Some(index) {
                let length = nbt.usize()?;
                remaining_nbt -= 1;
                next_nbt = if remaining_nbt > 0 {
                    Some(index.checked_add(nbt_index.usize()?).ok_or(Error::Truncated)?)
                } else {
                    None
                };
                Some(decode_block_entity(nbt.bytes(length)?)?)
            } else {
                None
            };
            blocks.push(Block {
                x: u8::try_from(x).map_err(|_| Error::Invalid("x does not fit"))?,
                y: u16::try_from(y).map_err(|_| Error::Invalid("y does not fit"))?,
                z: u8::try_from(z).map_err(|_| Error::Invalid("z does not fit"))?,
                state,
                nbt: attached,
            });
        }
        Ok(Entry::Listed(Listed { size: header.size, palette, blocks }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nbtx::{Compound, Value};

    fn palette_entry(name: &str, properties: &[(&str, &str)]) -> PaletteEntry {
        PaletteEntry {
            name: name.to_owned(),
            properties: properties.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect(),
        }
    }

    fn template(size: [u16; 3], extra: Option<Compound>) -> Vec<u8> {
        let palette = [palette_entry("minecraft:stone", &[]), palette_entry("minecraft:oak_log", &[("axis", "y")])];
        let mut blocks = Vec::new();
        for y in 0..size[1] {
            for z in 0..size[2] as u8 {
                for x in 0..size[0] as u8 {
                    blocks.push(Block {
                        x,
                        y,
                        z,
                        state: u16::from((x + z) % 2),
                        nbt: None,
                    });
                }
            }
        }
        if let Some(first) = blocks.first_mut() {
            first.nbt = extra;
        }
        write_listed(size, &palette.iter().collect::<Vec<_>>(), &blocks).expect("writes")
    }

    #[test]
    fn listed_and_raw_templates_decode_to_the_original_bytes() {
        let nbt = Compound::from_iter([("p".into(), Value::Int(5))]);
        let files = vec![
            ("a/first.bin".to_owned(), template([3, 2, 3], Some(nbt))),
            ("a/grid.mcstructure".to_owned(), vec![1, 2, 3, 4, 5]),
            ("b/second.bin".to_owned(), template([4, 4, 4], None)),
            ("b/weird.bin".to_owned(), vec![9, 9, 9]),
        ];
        let packed = encode_templates(&files).expect("encodes");
        let pack = TemplatePack::open(&packed).expect("opens");
        assert_eq!(pack.names(), ["a/first.bin", "a/grid.mcstructure", "b/second.bin", "b/weird.bin"]);
        for (name, bytes) in &files {
            assert_eq!(pack.get(name).expect("present").expect("decodes").to_bytes().expect("encodes"), *bytes, "{name}");
        }
        assert!(matches!(pack.get("a/first.bin").unwrap().unwrap(), Entry::Listed(_)));
        assert!(matches!(pack.get("b/weird.bin").unwrap().unwrap(), Entry::Raw(_)));
        let Entry::Listed(listed) = pack.get("a/first.bin").unwrap().unwrap() else { panic!("listed") };
        assert_eq!(listed.blocks.iter().filter(|block| block.nbt.is_some()).count(), 1);
        assert!(pack.get("missing").is_none());
    }

    #[test]
    fn unsorted_names_are_refused() {
        let files = vec![("b.bin".to_owned(), vec![1]), ("a.bin".to_owned(), vec![2])];
        assert!(encode_templates(&files).is_err());
    }

    #[test]
    fn a_damaged_pack_is_an_error() {
        let files = vec![("a.bin".to_owned(), template([2, 2, 2], None))];
        let mut packed = encode_templates(&files).unwrap();
        assert!(TemplatePack::open(&packed[..4]).is_err());
        packed[0] ^= 0xff;
        assert!(TemplatePack::open(&packed).is_err());
    }

    fn three_templates() -> Vec<(String, Vec<u8>)> {
        vec![
            ("a/house.bin".to_owned(), template([2, 2, 2], None)),
            ("a/raw.mcstructure".to_owned(), vec![1, 2, 3, 4, 5]),
            ("b/chest.bin".to_owned(), template([3, 1, 3], None)),
        ]
    }

    fn header_only(values: &[u64]) -> Vec<u8> {
        let mut inner = MAGIC.to_vec();
        for value in [0, 0, 1] {
            write(&mut inner, value);
        }
        write_text(&mut inner, "a.bin");
        inner.push(LISTED);
        for value in values {
            write(&mut inner, *value);
        }
        compress(&inner).unwrap()
    }

    #[test]
    fn every_truncation_is_an_error() {
        let packed = encode_templates(&three_templates()).unwrap();
        for length in 0..packed.len() {
            assert!(TemplatePack::open(&packed[..length]).is_err(), "{length}");
        }
        let inner = decompress(&packed).unwrap();
        for length in 0..inner.len() {
            assert!(TemplatePack::open(&compress(&inner[..length]).unwrap()).is_err(), "inner {length}");
        }
    }

    #[test]
    fn huge_declared_counts_are_errors() {
        for count in [u64::MAX >> 1, 1 << 40, u64::from(u32::MAX)] {
            for leading in 0..3 {
                let mut inner = MAGIC.to_vec();
                for _ in 0..leading {
                    write(&mut inner, 0);
                }
                write(&mut inner, count);
                assert!(TemplatePack::open(&compress(&inner).unwrap()).is_err(), "{count} after {leading}");
            }
        }
    }

    #[test]
    fn huge_template_headers_are_errors() {
        let huge = u64::MAX >> 1;
        assert!(TemplatePack::open(&header_only(&[1, 1, 1, 0, 0, 0, huge, huge, 0, 0, 0, 0])).is_err());
        assert!(TemplatePack::open(&header_only(&[1, 1, 1, 0, 0, 0, huge, huge, huge, huge, huge, huge])).is_err());
    }

    #[test]
    fn a_header_that_claims_blocks_it_does_not_have_fails_on_decode() {
        let huge = u64::MAX >> 1;
        let mut inner = MAGIC.to_vec();
        for value in [0, 0, 1] {
            write(&mut inner, value);
        }
        write_text(&mut inner, "a.bin");
        inner.push(LISTED);
        for value in [1, 1, 1, 0, huge, 0, 0, 0, 0, 0, 0, 0] {
            write(&mut inner, value);
        }
        let pack = TemplatePack::open(&compress(&inner).unwrap()).unwrap();
        assert!(pack.get("a.bin").unwrap().is_err());
    }

    #[test]
    fn an_unknown_kind_and_oversized_axes_are_errors() {
        let mut inner = MAGIC.to_vec();
        for value in [0, 0, 1] {
            write(&mut inner, value);
        }
        write_text(&mut inner, "a.bin");
        inner.push(9);
        assert!(TemplatePack::open(&compress(&inner).unwrap()).is_err());
        assert!(TemplatePack::open(&header_only(&[70_000])).is_err());
    }

    #[test]
    fn an_empty_pack_opens() {
        let packed = encode_templates(&[]).unwrap();
        assert!(TemplatePack::open(&packed).unwrap().names().is_empty());
    }

    #[test]
    fn missing_templates_are_reported() {
        let packed = encode_templates(&three_templates()).unwrap();
        let pack = TemplatePack::open(&packed).unwrap();
        assert!(pack.decode(99).is_err());
        assert!(pack.get("missing.bin").is_none());
    }
}
