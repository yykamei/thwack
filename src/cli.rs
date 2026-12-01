use std::env;
use std::ffi::OsString;
use std::io::{self, Stderr, Stdout, Write};
use std::process::exit;

use crate::args::{Args, HELP};
use crate::error::Result;
use crate::headless;
use crate::invoke::Libc;
use crate::logger;
use crate::screen::Screen;
use crate::terminal::Terminal;

pub fn safe_exit(code: i32, stdout: Stdout, stderr: Stderr) {
    let _ = stdout.lock().flush();
    let _ = stderr.lock().flush();
    exit(code)
}

/// The result of a run, mapped to a process exit code by the binary.
///
/// `Success` maps to 0 and `NoMatch` maps to 1. Runtime and usage errors are
/// returned as `Err` instead, so the caller can use their `exit_code`.
///
/// ```ignore
/// match run(args, DefaultTerminal, &mut stdout, false)? {
///     Outcome::Success => 0,
///     Outcome::NoMatch => 1,
/// }
/// ```
#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The run completed, including a printed match, help, version, or a
    /// finished TUI session.
    Success,
    /// The headless run completed but nothing matched the query.
    NoMatch,
}

/// Runs thwack and reports whether it produced a match.
///
/// `interactive` says whether stdin and stdout are both terminals. When they
/// are not, the headless front-end is used unless `--tui` is given. Callers
/// that cannot inspect a terminal pass `true` to keep the interactive default.
pub fn run<A: Iterator<Item = OsString>, W: Write, T: Terminal>(
    args: A,
    terminal: T,
    stdout: &mut W,
    interactive: bool,
) -> Result<Outcome> {
    let preferences = Args::new(args, env::vars_os()).parse()?;

    if let Some(ref path) = preferences.log_file {
        logger::init(path)?;
        log::debug!("Logger initialized!");
    }
    if preferences.help {
        print_and_flush(stdout, HELP)?;
        log::debug!("Show help and exit");
        return Ok(Outcome::Success);
    }
    if preferences.version {
        print_and_flush(
            stdout,
            &format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        )?;
        log::debug!("Show version and exit");
        return Ok(Outcome::Success);
    }

    if preferences.tui || (!preferences.print && interactive) {
        Screen::new(&preferences, &terminal, &Libc, stdout)?.start()?;
        Ok(Outcome::Success)
    } else {
        let matched = headless::run(&preferences, stdout)?;
        Ok(if matched {
            Outcome::Success
        } else {
            Outcome::NoMatch
        })
    }
}

/// Runs thwack with the interactive default and discards the outcome.
///
/// This is the compatibility entry point; use [`run`] when the exit code
/// matters.
pub fn entrypoint<A: Iterator<Item = OsString>, W: Write, T: Terminal>(
    args: A,
    terminal: T,
    stdout: &mut W,
) -> Result<()> {
    run(args, terminal, stdout, true).map(|_| ())
}

fn print_and_flush(buffer: &mut impl Write, content: &str) -> io::Result<()> {
    buffer.write_all(content.as_bytes())?;
    buffer.flush()
}

#[cfg(test)]
mod tests {
    use crate::DefaultTerminal;

    use super::*;

    macro_rules! args {
        ($($x:expr),+ $(,)?) => {
            vec![$(OsString::from($x)),+].into_iter()
        };
    }

    #[derive(Eq, PartialEq)]
    pub struct Buffer(Vec<u8>);

    impl Write for Buffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let _ = self.0.extend(buf);
            Ok(self.0.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }

        fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
            let _ = self.0.extend(buf);
            Ok(())
        }
    }

    #[test]
    fn show_help() {
        let args = args!["thwack", "--help"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(buffer.0, HELP.as_bytes().to_vec());
    }

    #[test]
    fn show_help_with_version() {
        let args = args!["thwack", "--help", "--version"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(buffer.0, HELP.as_bytes().to_vec());
    }

    #[test]
    fn show_help_with_query() {
        let args = args!["thwack", "--help", "--", "query"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(buffer.0, HELP.as_bytes().to_vec());
    }

    #[test]
    fn show_help_with_starting_point() {
        let args = args!["thwack", "--help", "--starting-point=/tmp"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(buffer.0, HELP.as_bytes().to_vec());
    }

    #[test]
    fn show_version() {
        let args = args!["thwack", "--version"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(
            buffer.0,
            format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")).as_bytes()
        );
    }

    #[test]
    fn show_version_with_query() {
        let args = args!["thwack", "--version", "--", "query"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(
            buffer.0,
            format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")).as_bytes()
        );
    }

    #[test]
    fn show_version_with_starting_point() {
        let args = args!["thwack", "--version", "--starting-point=/tmp"];
        let mut buffer = Buffer(vec![]);
        let result = entrypoint(args, DefaultTerminal, &mut buffer);
        assert!(result.is_ok());
        assert_eq!(
            buffer.0,
            format!("{} {}\n", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")).as_bytes()
        );
    }

    #[test]
    fn headless_modes_write_paths() {
        for args in [
            args!["thwack", "--print", "--", "README"],
            args!["thwack", "--", "README"],
        ] {
            let mut buffer = Buffer(vec![]);
            let result = run(args, DefaultTerminal, &mut buffer, false);
            assert_eq!(result.unwrap(), Outcome::Success);
            let output = String::from_utf8(buffer.0).unwrap();
            assert!(output.lines().any(|line| line == "README.md"));
        }
    }

    #[test]
    fn json_mode_writes_json_objects() {
        let args = args!["thwack", "--print", "--json", "--", "README"];
        let mut buffer = Buffer(vec![]);
        let result = run(args, DefaultTerminal, &mut buffer, false);
        assert_eq!(result.unwrap(), Outcome::Success);
        let output = String::from_utf8(buffer.0).unwrap();
        let records: Vec<serde_json::Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(records.iter().any(|value| value["relative"] == "README.md"));
    }

    #[test]
    fn print_mode_returns_no_match() {
        let args = args!["thwack", "--print", "--", "zzz_no_such_file_zzz"];
        let mut buffer = Buffer(vec![]);
        let result = run(args, DefaultTerminal, &mut buffer, false);
        assert_eq!(result.unwrap(), Outcome::NoMatch);
        assert!(buffer.0.is_empty());
    }

    #[test]
    fn print_and_tui_conflict() {
        let args = args!["thwack", "--print", "--tui"];
        let mut buffer = Buffer(vec![]);
        let result = run(args, DefaultTerminal, &mut buffer, false);
        assert_eq!(result.unwrap_err().exit_code, 2);
    }
}
