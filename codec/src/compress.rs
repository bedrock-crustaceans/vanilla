use std::io::{Read, Write};

use crate::error::{Error, Result};

const BUFFER: usize = 1 << 16;
const QUALITY: u32 = 11;
const WINDOW: u32 = 24;
const HEADER: usize = 8;
const MAX_PREALLOCATION: usize = 1 << 24;

pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut writer = brotli::CompressorWriter::new(Vec::new(), BUFFER, QUALITY, WINDOW);
    writer.write_all(data)?;
    writer.flush()?;
    let body = writer.into_inner();
    let mut out = Vec::with_capacity(HEADER + body.len());
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let header: [u8; HEADER] = data.get(..HEADER).ok_or(Error::Truncated)?.try_into().map_err(|_| Error::Truncated)?;
    let expected = usize::try_from(u64::from_le_bytes(header)).map_err(|_| Error::Invalid("length does not fit"))?;
    let mut out = Vec::with_capacity(expected.min(MAX_PREALLOCATION));
    brotli::Decompressor::new(&data[HEADER..], BUFFER).take((expected as u64).saturating_add(1)).read_to_end(&mut out)?;
    if out.len() != expected {
        return Err(Error::Invalid("decompressed length differs from the header"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_survives_a_round_trip() {
        let data: Vec<u8> = (0..50_000u32).flat_map(|value| (value % 251).to_le_bytes()).collect();
        let packed = compress(&data).unwrap();
        assert!(packed.len() < data.len() / 4);
        assert_eq!(decompress(&packed).unwrap(), data);
    }

    #[test]
    fn empty_and_damaged_input_is_handled() {
        assert_eq!(decompress(&compress(&[]).unwrap()).unwrap(), Vec::<u8>::new());
        assert!(decompress(&[1, 2, 3]).is_err());
        let mut packed = compress(b"hello hello hello hello").unwrap();
        packed[0] ^= 0xff;
        assert!(decompress(&packed).is_err());
    }

    #[test]
    fn a_huge_declared_length_is_an_error_without_allocating_it() {
        let mut packed = compress(b"hello").unwrap();
        packed[..8].copy_from_slice(&(1u64 << 46).to_le_bytes());
        assert!(decompress(&packed).is_err());
        packed[..8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(decompress(&packed).is_err());
    }

    #[test]
    fn a_stream_longer_than_declared_is_an_error() {
        let mut packed = compress(b"hello hello hello").unwrap();
        packed[..8].copy_from_slice(&2u64.to_le_bytes());
        assert!(decompress(&packed).is_err());
    }

    #[test]
    fn every_truncation_of_a_stream_is_an_error() {
        let data: Vec<u8> = (0..2000u32).flat_map(|value| value.to_le_bytes()).collect();
        let packed = compress(&data).unwrap();
        for length in 0..packed.len() {
            assert!(decompress(&packed[..length]).is_err(), "{length}");
        }
    }
}
