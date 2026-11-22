use crate::error::{Error, Result};

pub fn write(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

pub fn write_text(out: &mut Vec<u8>, text: &str) {
    write(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

pub fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

pub fn unzigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn position(&self) -> usize {
        self.at
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.at == self.data.len()
    }

    pub fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let byte = *self.data.get(self.at).ok_or(Error::Truncated)?;
            self.at += 1;
            let payload = u64::from(byte & 0x7f);
            if shift == 63 && payload > 1 {
                return Err(Error::Invalid("varint overflows 64 bits"));
            }
            value |= payload << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
            if shift > 63 {
                return Err(Error::Invalid("varint is too long"));
            }
        }
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    pub fn count(&mut self) -> Result<usize> {
        let count = self.usize()?;
        if count > self.remaining() {
            return Err(Error::Truncated);
        }
        Ok(count)
    }

    pub fn usize(&mut self) -> Result<usize> {
        usize::try_from(self.varint()?).map_err(|_| Error::Invalid("length does not fit"))
    }

    pub fn bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(length).ok_or(Error::Truncated)?;
        let slice = self.data.get(self.at..end).ok_or(Error::Truncated)?;
        self.at = end;
        Ok(slice)
    }

    pub fn text(&mut self) -> Result<&'a str> {
        let length = self.usize()?;
        std::str::from_utf8(self.bytes(length)?).map_err(|_| Error::Utf8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_and_zigzag_round_trip() {
        let mut out = Vec::new();
        let values = [0u64, 1, 127, 128, 300, 16_384, u64::from(u32::MAX), u64::MAX >> 1];
        for value in values {
            write(&mut out, value);
        }
        let mut reader = Reader::new(&out);
        for value in values {
            assert_eq!(reader.varint().unwrap(), value);
        }
        assert!(reader.is_empty());
        for value in [0i64, 1, -1, 2, -2, 1_000_000, -1_000_000, i64::MAX, i64::MIN] {
            assert_eq!(unzigzag(zigzag(value)), value);
        }
    }

    #[test]
    fn a_truncated_varint_is_an_error() {
        assert!(Reader::new(&[0x80]).varint().is_err());
        assert!(Reader::new(&[]).varint().is_err());
    }

    #[test]
    fn zigzag_covers_the_extremes() {
        assert_eq!(zigzag(i64::MIN), u64::MAX);
        assert_eq!(zigzag(i64::MAX), u64::MAX - 1);
        assert_eq!(zigzag(0), 0);
        assert_eq!(zigzag(-1), 1);
        for value in [i64::MIN, i64::MAX, i64::from(i32::MIN), i64::from(i32::MAX), i64::from(i32::MIN) - 1, i64::from(i32::MAX) + 1] {
            assert_eq!(unzigzag(zigzag(value)), value);
            let mut out = Vec::new();
            write(&mut out, zigzag(value));
            assert_eq!(Reader::new(&out).varint().unwrap(), zigzag(value));
        }
    }

    #[test]
    fn the_largest_varint_is_ten_bytes() {
        let mut out = Vec::new();
        write(&mut out, u64::MAX);
        assert_eq!(out.len(), 10);
        assert_eq!(Reader::new(&out).varint().unwrap(), u64::MAX);
    }

    #[test]
    fn overlong_varints_are_errors() {
        assert!(Reader::new(&[0x80; 11]).varint().is_err());
        let mut eleven = vec![0xff; 10];
        eleven.push(0x01);
        assert!(Reader::new(&eleven).varint().is_err());
        let mut overflowing = vec![0xff; 9];
        overflowing.push(0x02);
        assert!(Reader::new(&overflowing).varint().is_err());
    }

    #[test]
    fn every_truncation_of_a_varint_is_an_error() {
        let mut out = Vec::new();
        write(&mut out, u64::MAX);
        for length in 0..out.len() {
            assert!(Reader::new(&out[..length]).varint().is_err(), "{length}");
        }
    }

    #[test]
    fn declared_lengths_beyond_the_data_are_errors() {
        let mut out = Vec::new();
        write(&mut out, u64::MAX >> 1);
        assert!(Reader::new(&out).bytes(usize::MAX).is_err());
        assert!(Reader::new(&out).text().is_err());
        assert!(Reader::new(&out).count().is_err());
    }
}
