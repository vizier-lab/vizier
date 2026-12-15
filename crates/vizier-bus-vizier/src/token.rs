//! The cluster's shared secret.

use std::fmt;
use std::path::Path;

use subtle::ConstantTimeEq;

pub const TOKEN_ENV: &str = "VIZIER_BUS_TOKEN";
pub const TOKEN_FILE_ENV: &str = "VIZIER_BUS_TOKEN_FILE";

/// The secret every node of a cluster presents to the bus. Never printed.
#[derive(Clone)]
pub struct BusToken(String);

impl fmt::Debug for BusToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BusToken(***)")
    }
}

/// Why no token could be read. Names variables, never values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    Missing,
    Ambiguous,
    Empty,
    Unreadable(String),
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => {
                write!(f, "bus: set {TOKEN_ENV} or {TOKEN_FILE_ENV}; the vizier bus never runs without a secret")
            }
            Self::Ambiguous => write!(f, "bus: set only one of {TOKEN_ENV} and {TOKEN_FILE_ENV}"),
            Self::Empty => write!(f, "bus: the secret in {TOKEN_ENV} or {TOKEN_FILE_ENV} is empty"),
            Self::Unreadable(kind) => write!(f, "bus: could not read the file {TOKEN_FILE_ENV} names ({kind})"),
        }
    }
}

impl std::error::Error for TokenError {}

impl BusToken {
    /// A token from its text. For tests and for callers that already hold the secret.
    pub fn new(secret: impl Into<String>) -> Result<Self, TokenError> {
        let secret = secret.into();
        if secret.is_empty() {
            return Err(TokenError::Empty);
        }
        Ok(Self(secret))
    }

    /// The token from the environment, `var` reading one variable.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Result<Self, TokenError> {
        let direct = var(TOKEN_ENV).filter(|v| !v.is_empty());
        let file = var(TOKEN_FILE_ENV).filter(|v| !v.is_empty());
        match (direct, file) {
            (Some(_), Some(_)) => Err(TokenError::Ambiguous),
            (Some(secret), None) => Self::new(secret),
            (None, Some(path)) => {
                let text = std::fs::read_to_string(Path::new(&path))
                    .map_err(|e| TokenError::Unreadable(e.kind().to_string()))?;
                Self::new(text.trim_end_matches(['\r', '\n']))
            }
            (None, None) => Err(TokenError::Missing),
        }
    }

    #[cfg(feature = "client")]
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    /// Equality that takes as long for a near miss as for a far one.
    pub fn matches(&self, presented: &str) -> bool {
        self.0.as_bytes().ct_eq(presented.as_bytes()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }

    #[test]
    fn exactly_one_source() {
        assert_eq!(BusToken::from_env(env(&[])).unwrap_err(), TokenError::Missing);
        assert_eq!(
            BusToken::from_env(env(&[(TOKEN_ENV, "a"), (TOKEN_FILE_ENV, "/x")])).unwrap_err(),
            TokenError::Ambiguous
        );
        assert!(BusToken::from_env(env(&[(TOKEN_ENV, "s3cret")])).unwrap().matches("s3cret"));
    }

    #[test]
    fn a_file_loses_its_trailing_newline() {
        let path = std::env::temp_dir().join(format!("vizier-bus-token-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, "s3cret\n").unwrap();
        let token = BusToken::from_env(env(&[(TOKEN_FILE_ENV, path.to_str().unwrap())])).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(token.matches("s3cret"));
        assert!(!token.matches("s3cret\n"));
    }

    #[test]
    fn nothing_prints_the_secret() {
        let token = BusToken::new("s3cret").unwrap();
        assert!(!format!("{token:?}").contains("s3cret"));
        for e in [TokenError::Missing, TokenError::Ambiguous, TokenError::Empty] {
            assert!(!e.to_string().contains("s3cret"));
        }
    }
}
