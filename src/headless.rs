use std::io::Write;

use crate::candidates::Candidates;
use crate::error::Result;
use crate::escape::escape_control;
use crate::preferences::Preferences;
use crate::query::Query;
use crate::starting_point::StartingPoint;
use crate::tree::{Tree, discover_repo};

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
        let target = if preferences.absolute {
            path.absolute()
        } else {
            path.relative()
        };
        writeln!(stdout, "{}", escape_control(target))?;
    }
    Ok(true)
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
