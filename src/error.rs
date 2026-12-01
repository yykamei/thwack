use std::error;
use std::ffi::NulError;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::result::Result as StdResult;

use crate::escape::sanitize;

const ERROR: i32 = 2;

pub type Result<T> = StdResult<T, Error>;

#[derive(Debug)]
pub enum ErrorKind {
    Args,
    Clipboard,
    InvalidUnicode,
    IO,
    Json,
    Terminal,
    Exec,
    NulError,
    Usage,
}

#[derive(Debug)]
pub struct Error {
    pub(crate) message: String,
    pub kind: ErrorKind,
    pub source: Option<Box<dyn error::Error>>,
    pub exit_code: i32,
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.message, f)
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        self.source.as_deref()
    }
}

impl Error {
    pub fn args(message: &str) -> Self {
        // TODO: Maybe, more information is required?
        Self {
            message: message.to_string(),
            kind: ErrorKind::Args,
            source: None,
            exit_code: ERROR,
        }
    }

    /// Creates an error caused by invalid command-line input.
    ///
    /// Errors exit with 2; 1 is reserved for a run that found no match.
    pub fn usage(message: &str) -> Self {
        Self {
            message: message.to_string(),
            kind: ErrorKind::Usage,
            source: None,
            exit_code: ERROR,
        }
    }

    pub fn clipboard(error: Box<dyn std::error::Error + Send + Sync>) -> Self {
        Self {
            message: format!("Failed to handle clipboard: {}", error),
            kind: ErrorKind::Clipboard,
            source: Some(error),
            exit_code: ERROR,
        }
    }

    pub fn invalid_unicode(message: &str) -> Self {
        Self {
            message: message.to_string(),
            kind: ErrorKind::InvalidUnicode,
            source: None,
            exit_code: ERROR,
        }
    }

    pub fn exec(message: &str) -> Self {
        Self {
            message: message.to_string(),
            kind: ErrorKind::Exec,
            source: None,
            exit_code: ERROR,
        }
    }

    /// Creates an error from a JSON serialization failure.
    pub fn json(error: serde_json::Error) -> Self {
        Self {
            message: format!("Failed to serialize a match: {}", error),
            kind: ErrorKind::Json,
            source: Some(Box::new(error)),
            exit_code: ERROR,
        }
    }

    /// Returns whether a consumer closed the output pipe before thwack finished
    /// writing.
    ///
    /// A broken pipe is not a failure: the consumer already has the output it
    /// asked for, so the caller should exit successfully.
    pub fn is_broken_pipe(&self) -> bool {
        self.source
            .as_deref()
            .and_then(|error| error.downcast_ref::<io::Error>())
            .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        let detail = sanitize(&error.to_string());
        Self {
            message: format!(
                "Unhandled IO error happened. See the details from .source: {}",
                detail
            ),
            kind: ErrorKind::IO,
            source: Some(Box::new(error)),
            exit_code: ERROR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_error_message_strips_control_characters() {
        let err = Error::from(std::io::Error::new(
            std::io::ErrorKind::Other,
            "bad\x1b[31mname",
        ));
        assert_eq!(
            format!("{}", err),
            "Unhandled IO error happened. See the details from .source: bad[31mname"
        );
    }

    #[test]
    fn usage_errors_exit_with_two() {
        assert_eq!(Error::usage("bad arguments").exit_code, 2);
    }

    #[test]
    fn runtime_errors_exit_with_two() {
        assert_eq!(Error::args("runtime failure").exit_code, 2);
    }

    #[test]
    fn json_errors_exit_with_two() {
        let error = Error::json(serde_json::from_str::<i32>("not json").unwrap_err());
        assert_eq!(error.exit_code, 2);
    }

    #[test]
    fn recognizes_a_broken_pipe() {
        let error = Error::from(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "closed",
        ));
        assert!(error.is_broken_pipe());
    }

    #[test]
    fn does_not_treat_other_io_errors_as_a_broken_pipe() {
        let error = Error::from(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied",
        ));
        assert!(!error.is_broken_pipe());
    }
}

impl From<NulError> for Error {
    fn from(error: NulError) -> Self {
        Self {
            message: format!(
                "The string contains nul bytes. See the details from .source: {}",
                error
            ),
            kind: ErrorKind::NulError,
            source: Some(Box::new(error)),
            exit_code: ERROR,
        }
    }
}
