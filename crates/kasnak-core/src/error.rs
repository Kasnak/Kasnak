//! Shared error type.

/// Errors shared across Kasnak crates. Crates may wrap this in their own error types,
/// but public APIs at crate boundaries return [`Result`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A feature that exists in the API but is not implemented yet.
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
    /// The input is valid in form but cannot be processed (e.g. an empty shape).
    #[error("invalid input: {0}")]
    Invalid(String),
    /// The input uses something this version does not support.
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// Malformed data while parsing a file or string.
    #[error("parse error: {0}")]
    Parse(String),
    /// I/O problem (files, network).
    #[error("i/o error: {0}")]
    Io(String),
    /// Anything else.
    #[error("{0}")]
    Other(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Parse(e.to_string())
    }
}

/// Shorthand result type.
pub type Result<T> = std::result::Result<T, Error>;
