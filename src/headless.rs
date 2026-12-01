use std::io::Write;

use serde::Serialize;

use crate::candidates::Candidates;
use crate::error::{Error, Result};
use crate::escape::{escape_control, escape_json_controls};
use crate::matched_path::MatchedPath;
use crate::preferences::{OutputFormat, Preferences};
use crate::query::Query;
use crate::starting_point::StartingPoint;
use crate::tree::{Tree, discover_repo};

/// One line of the JSON output.
#[derive(Serialize)]
struct JsonMatch<'a> {
    relative: &'a str,
    absolute: &'a str,
    level: &'static str,
    distance: usize,
    depth: usize,
    positions: &'a [usize],
}

/// Runs a non-interactive search and writes the ranked matches to `stdout`.
///
/// Returns `true` when at least one path is written and `false` when nothing
/// matches, so the caller can map the result to an exit code.
pub(crate) fn run<W: Write>(preferences: &Preferences, stdout: &mut W) -> Result<bool> {
    let starting_point = StartingPoint::new(&preferences.starting_point)?;
    let repo = discover_repo(&preferences.starting_point, preferences.gitignore);
    let tree = Tree::new(starting_point.as_ref(), repo.as_ref())?;
    let query = Query::new(&preferences.query);
    let max_paths = preferences.limit.unwrap_or(usize::MAX);
    let candidates = Candidates::new(max_paths, &starting_point, &tree, &query)?;

    if candidates.paths().is_empty() {
        return Ok(false);
    }
    for path in candidates.paths() {
        match preferences.output {
            OutputFormat::Plain => write_plain(stdout, path, preferences.absolute)?,
            OutputFormat::Null => write_null(stdout, path, preferences.absolute)?,
            OutputFormat::Json => write_json(stdout, path)?,
        }
    }
    Ok(true)
}

fn write_plain<W: Write>(out: &mut W, path: &MatchedPath, absolute: bool) -> Result<()> {
    let target = if absolute {
        path.absolute()
    } else {
        path.relative()
    };
    writeln!(out, "{}", escape_control(target))?;
    Ok(())
}

fn write_null<W: Write>(out: &mut W, path: &MatchedPath, absolute: bool) -> Result<()> {
    let target = if absolute {
        path.absolute()
    } else {
        path.relative()
    };
    out.write_all(target.as_bytes())?;
    out.write_all(b"\0")?;
    Ok(())
}

fn write_json<W: Write>(out: &mut W, path: &MatchedPath) -> Result<()> {
    let record = JsonMatch {
        relative: path.relative(),
        absolute: path.absolute(),
        level: path.level().as_str(),
        distance: path.distance(),
        depth: path.depth(),
        positions: path.relative_positions(),
    };
    let line = serde_json::to_string(&record).map_err(Error::json)?;
    writeln!(out, "{}", escape_json_controls(&line))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs::{File, create_dir_all};
    use std::path::Path;

    use super::*;

    fn create_file(dir: &Path, relative: &str) {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            create_dir_all(parent).unwrap();
        }
        File::create(path).unwrap();
    }

    fn preferences_for(dir: &Path, query: &str) -> Preferences {
        Preferences {
            starting_point: dir.to_str().unwrap().to_string(),
            query: query.to_string(),
            gitignore: false,
            ..Preferences::default()
        }
    }

    #[test]
    fn prints_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/error.rs");
        create_file(dir.path(), "README.md");
        let preferences = preferences_for(dir.path(), "error");
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(
            String::from_utf8(out).unwrap().replace('\\', "/"),
            "src/error.rs\n"
        );
    }

    #[test]
    fn prints_json_objects() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/error.rs");
        let mut preferences = preferences_for(dir.path(), "error");
        preferences.output = OutputFormat::Json;
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        let value: serde_json::Value =
            serde_json::from_str(String::from_utf8(out).unwrap().trim()).unwrap();
        assert_eq!(value["level"], "exact");
        assert_eq!(value["distance"], 4);
        assert_eq!(value["depth"], 1);
        assert_eq!(value["positions"], serde_json::json!([4, 5, 6, 7, 8]));
        assert_eq!(
            value["relative"].as_str().unwrap().replace('\\', "/"),
            "src/error.rs"
        );
        assert!(
            value["absolute"]
                .as_str()
                .unwrap()
                .replace('\\', "/")
                .ends_with("src/error.rs")
        );
    }

    #[test]
    fn prints_nul_separated_paths() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a.rs");
        create_file(dir.path(), "b.rs");
        let mut preferences = preferences_for(dir.path(), ".rs");
        preferences.output = OutputFormat::Null;
        preferences.limit = None;
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(out, b"a.rs\0b.rs\0".to_vec());
    }

    #[cfg(unix)]
    #[test]
    fn json_escapes_a_filename_with_a_newline() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a\nb.rs");
        let mut preferences = preferences_for(dir.path(), "b.rs");
        preferences.output = OutputFormat::Json;
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        let value: serde_json::Value =
            serde_json::from_str(String::from_utf8(out).unwrap().trim()).unwrap();
        assert_eq!(value["relative"], "a\nb.rs");
    }

    #[cfg(unix)]
    #[test]
    fn json_escapes_unsafe_characters() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a\x1bb.rs");
        create_file(dir.path(), "c\u{9b}d.rs");
        create_file(dir.path(), "e\u{2028}f.rs");
        let mut preferences = preferences_for(dir.path(), ".rs");
        preferences.output = OutputFormat::Json;
        preferences.limit = None;
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        let output = String::from_utf8(out).unwrap();
        assert!(!output.contains('\u{1b}'));
        assert!(!output.contains('\u{9b}'));
        assert!(!output.contains('\u{2028}'));
        for line in output.lines() {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            assert!(value["relative"].is_string());
        }
    }

    struct BrokenPipeWriter;

    impl std::io::Write for BrokenPipeWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "closed",
            ))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn json_output_reports_a_broken_pipe() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a.rs");
        let mut preferences = preferences_for(dir.path(), ".rs");
        preferences.output = OutputFormat::Json;
        let error = run(&preferences, &mut BrokenPipeWriter).unwrap_err();
        assert!(error.is_broken_pipe());
    }

    #[test]
    fn prints_absolute_paths_when_requested() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/error.rs");
        let mut preferences = preferences_for(dir.path(), "error");
        preferences.absolute = true;
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        let expected = dir.path().canonicalize().unwrap().join("src/error.rs");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("{}\n", expected.to_str().unwrap())
        );
    }

    #[test]
    fn respects_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.rs", "b.rs", "c.rs"] {
            create_file(dir.path(), name);
        }
        let mut preferences = preferences_for(dir.path(), ".rs");
        preferences.limit = Some(2);
        let mut out = Vec::new();
        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(String::from_utf8(out).unwrap().lines().count(), 2);

        preferences.limit = None;
        let mut out = Vec::new();
        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(String::from_utf8(out).unwrap().lines().count(), 3);
    }

    #[test]
    fn returns_false_when_nothing_matches() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/error.rs");
        let preferences = preferences_for(dir.path(), "zzz_no_such_file");
        let mut out = Vec::new();

        assert!(!run(&preferences, &mut out).unwrap());
        assert!(out.is_empty());
    }

    #[test]
    fn prints_all_paths_for_an_empty_query() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a.rs");
        create_file(dir.path(), "b.rs");
        let preferences = preferences_for(dir.path(), "");
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(String::from_utf8(out).unwrap().lines().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn escapes_control_characters_in_filenames() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "a\nb.rs");
        create_file(dir.path(), "c\x1bd.rs");
        let preferences = preferences_for(dir.path(), ".rs");
        let mut out = Vec::new();

        assert!(run(&preferences, &mut out).unwrap());
        assert_eq!(String::from_utf8(out).unwrap(), "a\\nb.rs\nc\\u{1b}d.rs\n");
    }
}
