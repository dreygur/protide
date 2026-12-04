use thiserror::Error;

/// Why a .http document did not parse. Every line is 1 indexed.
#[derive(Debug, Error)]
pub enum ParseError {
    #[error("Unexpected token at line {line}: expected {expected}, got {got}")]
    UnexpectedToken {
        line: usize,
        expected: String,
        got: String,
    },

    #[error("Missing URL at line {line}")]
    MissingUrl { line: usize },

    #[error("Invalid protocol at line {line}: {protocol}")]
    InvalidProtocol { line: usize, protocol: String },
}

impl ParseError {
    /// The 1 indexed line the error blames.
    pub fn line(&self) -> usize {
        match self {
            Self::UnexpectedToken { line, .. }
            | Self::MissingUrl { line }
            | Self::InvalidProtocol { line, .. } => *line,
        }
    }
}
