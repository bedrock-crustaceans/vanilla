use std::fmt;

#[derive(Debug)]
pub enum Error {
    Truncated,
    Invalid(&'static str),
    Utf8,
    Compression(String),
    Nbt(String),
    Mismatch(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => formatter.write_str("the data ends too early"),
            Self::Invalid(what) => write!(formatter, "invalid data: {what}"),
            Self::Utf8 => formatter.write_str("a string is not valid utf-8"),
            Self::Compression(message) => write!(formatter, "compression: {message}"),
            Self::Nbt(message) => write!(formatter, "nbt: {message}"),
            Self::Mismatch(name) => {
                write!(formatter, "{name} does not decode to the original bytes")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Compression(error.to_string())
    }
}
