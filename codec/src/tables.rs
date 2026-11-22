use std::ops::Range;

use crate::compress::{compress, decompress};
use crate::error::{Error, Result};
use crate::varint::{Reader, write, write_text};

const MAGIC: &[u8; 4] = b"BVB1";

#[derive(Debug, Clone)]
pub struct TableEntry {
    pub name: Range<usize>,
    pub data: Range<usize>,
}

pub struct TableLayout {
    buffer: Vec<u8>,
    entries: Vec<TableEntry>,
}

impl TableLayout {
    pub fn entries(&self) -> &[TableEntry] {
        &self.entries
    }

    pub fn into_buffer(self) -> Vec<u8> {
        self.buffer
    }

    pub fn name(&self, entry: &TableEntry) -> &str {
        std::str::from_utf8(&self.buffer[entry.name.clone()]).expect("names are checked when the layout is decoded")
    }

    pub fn data(&self, entry: &TableEntry) -> &[u8] {
        &self.buffer[entry.data.clone()]
    }
}

pub fn encode_tables(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    if files.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(Error::Invalid("table names must be sorted and unique"));
    }
    let mut out = MAGIC.to_vec();
    write(&mut out, files.len() as u64);
    for (name, bytes) in files {
        write_text(&mut out, name);
        write(&mut out, bytes.len() as u64);
    }
    for (_, bytes) in files {
        out.extend_from_slice(bytes);
    }
    let packed = compress(&out)?;
    let layout = decode_tables(&packed)?;
    if layout.entries().len() != files.len() {
        return Err(Error::Mismatch("table count".to_owned()));
    }
    for ((name, bytes), entry) in files.iter().zip(layout.entries()) {
        if layout.name(entry) != name || layout.data(entry) != bytes {
            return Err(Error::Mismatch(name.clone()));
        }
    }
    Ok(packed)
}

pub fn decode_tables(compressed: &[u8]) -> Result<TableLayout> {
    let buffer = decompress(compressed)?;
    let mut reader = Reader::new(&buffer);
    if reader.bytes(MAGIC.len())? != MAGIC {
        return Err(Error::Invalid("not a table pack"));
    }
    let count = reader.count()?;
    let mut names = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    for _ in 0..count {
        let length = reader.usize()?;
        let start = reader.position();
        std::str::from_utf8(reader.bytes(length)?).map_err(|_| Error::Utf8)?;
        names.push(start..start + length);
        lengths.push(reader.usize()?);
    }
    let mut cursor = reader.position();
    let mut entries = Vec::with_capacity(count);
    for (name, length) in names.into_iter().zip(lengths) {
        let end = cursor.checked_add(length).ok_or(Error::Truncated)?;
        entries.push(TableEntry { name, data: cursor..end });
        cursor = end;
    }
    if cursor != buffer.len() {
        return Err(Error::Invalid("table lengths do not match the data"));
    }
    Ok(TableLayout { buffer, entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_round_trip_and_keep_their_order() {
        let files = vec![
            ("biomes/plains.json".to_owned(), b"{\"a\": 1}".to_vec()),
            ("biomes/zzz.json".to_owned(), Vec::new()),
            ("features/x.json".to_owned(), vec![0u8; 5000]),
        ];
        let mut sorted = files.clone();
        sorted.sort();
        let packed = encode_tables(&sorted).expect("encodes");
        let layout = decode_tables(&packed).expect("decodes");
        let names: Vec<&str> = layout.entries().iter().map(|entry| layout.name(entry)).collect();
        assert_eq!(names, ["biomes/plains.json", "biomes/zzz.json", "features/x.json"]);
        assert_eq!(layout.data(&layout.entries()[0]), b"{\"a\": 1}");
        assert!(layout.data(&layout.entries()[1]).is_empty());
        assert_eq!(layout.data(&layout.entries()[2]).len(), 5000);
    }

    #[test]
    fn unsorted_or_damaged_input_is_refused() {
        assert!(encode_tables(&[("b".to_owned(), vec![]), ("a".to_owned(), vec![])]).is_err());
        let packed = encode_tables(&[("a".to_owned(), vec![1, 2, 3])]).unwrap();
        assert!(decode_tables(&packed[..5]).is_err());
    }

    #[test]
    fn every_truncation_is_an_error() {
        let files = vec![("a/one.json".to_owned(), b"{}".to_vec()), ("b/two.json".to_owned(), vec![7; 300])];
        let packed = encode_tables(&files).unwrap();
        for length in 0..packed.len() {
            assert!(decode_tables(&packed[..length]).is_err(), "{length}");
        }
        let inner = decompress(&packed).unwrap();
        for length in 0..inner.len() {
            assert!(decode_tables(&compress(&inner[..length]).unwrap()).is_err(), "inner {length}");
        }
    }

    #[test]
    fn a_huge_declared_count_is_an_error() {
        for count in [u64::MAX >> 1, u64::from(u32::MAX), 1 << 40] {
            let mut inner = MAGIC.to_vec();
            write(&mut inner, count);
            assert!(decode_tables(&compress(&inner).unwrap()).is_err());
        }
    }

    #[test]
    fn a_huge_name_or_data_length_is_an_error() {
        let mut inner = MAGIC.to_vec();
        write(&mut inner, 1);
        write(&mut inner, u64::MAX >> 1);
        assert!(decode_tables(&compress(&inner).unwrap()).is_err());
        let mut inner = MAGIC.to_vec();
        write(&mut inner, 1);
        write_text(&mut inner, "a");
        write(&mut inner, u64::MAX >> 1);
        assert!(decode_tables(&compress(&inner).unwrap()).is_err());
    }

    #[test]
    fn invalid_names_are_errors() {
        let mut inner = MAGIC.to_vec();
        write(&mut inner, 1);
        write(&mut inner, 1);
        inner.push(0xff);
        write(&mut inner, 0);
        assert!(decode_tables(&compress(&inner).unwrap()).is_err());
    }
}
