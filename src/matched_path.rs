use std::cmp::Ordering;
use std::collections::VecDeque;
use std::fmt::{self, Display, Formatter};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MatchedPath {
    /// *absolute* is an absolute path/
    absolute: String,

    /// *relative* is a path to `starting_point` passed as an argument of `new`.
    ///
    /// CAUTION: You should not pass it as a target file for command
    ///          because `starting_point` sometimes differs from the current working directory,
    ///          in which this program is run.
    relative: String,

    /// *level* indicates the `MatchedPath` is exactly contained, partial contained, or approximately contained in the `relative`.
    level: MatchLevel,

    /// *depth* is the number of path separator.
    depth: usize,

    /// *absolute_positions* is a vector containing the matched indices of *absolute*.
    absolute_positions: Vec<usize>,

    /// *relative_positions* is a vector containing the matched indices of *relative*.
    relative_positions: Vec<usize>,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Chunk {
    value: String,
    matched: bool,
}

impl MatchedPath {
    /// Creates an instance of `MatchedPath`.
    pub(crate) fn new(query: &str, starting_point: &str, absolute: &str) -> Option<Self> {
        let relative = relative(starting_point, absolute);
        let depth = depth_from(relative);
        let absolute_positions = positions_from(query, absolute)?;
        let relative_positions = positions_from(query, relative)?;
        let level = MatchLevel::new(query, relative);
        Some(Self {
            absolute: absolute.to_string(),
            relative: relative.to_string(),
            depth,
            level,
            absolute_positions,
            relative_positions,
        })
    }

    /// Returns the absolute path.
    pub(crate) fn absolute(&self) -> &str {
        &self.absolute
    }

    /// Returns the relative path.
    pub(crate) fn relative(&self) -> &str {
        &self.relative
    }

    /// Returns the ranking level of this match.
    pub(crate) fn level(&self) -> MatchLevel {
        self.level
    }

    /// Returns the number of path separators in the relative path.
    pub(crate) fn depth(&self) -> usize {
        self.depth
    }

    /// Returns the matched byte offsets in the relative path.
    pub(crate) fn relative_positions(&self) -> &[usize] {
        &self.relative_positions
    }

    /// Returns the truncated absolute path.
    pub(crate) fn truncated_absolute(&self, max_width: usize) -> String {
        let chunks = self.absolute_chunks(max_width);
        chunks.iter().map(|c| format!("{}", c)).collect()
    }

    /// Returns the truncated relative path.
    pub(crate) fn truncated_relative(&self, max_width: usize) -> String {
        let chunks = self.relative_chunks(max_width);
        chunks.iter().map(|c| format!("{}", c)).collect()
    }

    /// Returns the chunks of `absolute`. This generates reduced chunks if the width of the `absolute` exceeds the `max_width`.
    pub(crate) fn absolute_chunks(&self, max_width: usize) -> Vec<Chunk> {
        chunks_from(&self.absolute, &self.absolute_positions[..], max_width)
    }

    /// Returns the chunks of `relative`. This generates reduced chunks if the width of the `absolute` exceeds the `max_width`.
    pub(crate) fn relative_chunks(&self, max_width: usize) -> Vec<Chunk> {
        chunks_from(&self.relative, &self.relative_positions[..], max_width)
    }

    /// Calculate the total distance between each position.
    /// For example, if the `positions` is `vec![1, 2, 3]`, then the distance will be `2`.
    /// If the `positions` is `vec![1, 4, 5]`, then the distance will be `4`.
    /// The least distance is `length of query - 1`.
    pub(crate) fn distance(&self) -> usize {
        let mut iter = self.relative_positions.iter().peekable();
        let mut total = 0;
        while let Some(pos) = iter.next() {
            if let Some(next) = iter.peek() {
                total += *next - pos;
            }
        }
        total
    }
}

impl Display for MatchedPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.relative, f)
    }
}

impl Ord for MatchedPath {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.level.cmp(&other.level) {
            Ordering::Equal => match self.distance().cmp(&other.distance()) {
                Ordering::Equal => match self.depth.cmp(&other.depth) {
                    Ordering::Equal => self.relative.cmp(&other.relative),
                    any => any,
                },
                any => any,
            },
            any => any,
        }
    }
}

impl PartialOrd for MatchedPath {
    fn partial_cmp(&self, other: &MatchedPath) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Chunk {
    pub(crate) fn matched(&self) -> bool {
        self.matched
    }
}

impl Display for Chunk {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.value, f)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, PartialOrd, Eq, Ord)]
pub(crate) enum MatchLevel {
    Exact,
    Partial,
    Approximate,
}

impl MatchLevel {
    /// Returns the level as the string used in the JSON output.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            MatchLevel::Exact => "exact",
            MatchLevel::Partial => "partial",
            MatchLevel::Approximate => "approximate",
        }
    }

    // On Windows `normalize_query` returns an owned `String`, so the `&` is
    // required; on other platforms it is already a `&str` and the borrow is redundant.
    #[cfg_attr(
        not(target_os = "windows"),
        allow(clippy::needless_borrows_for_generic_args)
    )]
    fn new(query: &str, relative: &str) -> Self {
        if query.is_empty() {
            return MatchLevel::Approximate;
        }

        let query = query.to_lowercase();
        let relative = normalize_query(relative).to_lowercase();

        if query.starts_with(&['/', '\\'][..]) {
            return if relative.contains(&query) {
                MatchLevel::Exact
            } else {
                MatchLevel::Approximate
            };
        }
        if query == relative || relative.contains(&normalize_query(&format!("/{}", query))) {
            MatchLevel::Exact
        } else if relative.contains(&normalize_query(&query)) {
            MatchLevel::Partial
        } else {
            MatchLevel::Approximate
        }
    }
}

/// Generates relative from the `starting_point` and `absolute`.
fn relative<'a>(starting_point: &'a str, absolute: &'a str) -> &'a str {
    let relative = absolute
        .strip_prefix(starting_point)
        .expect("The passed starting_point must be prefix of the path.");
    if relative.starts_with(&['/', '\\'][..]) {
        &relative[1..]
    } else {
        relative
    }
}

/// Calculates depth of the `relative` by counting `'/'` or `'\\'`.
fn depth_from(relative: &str) -> usize {
    relative.graphemes(true).fold(
        0,
        |acc, c| {
            if c == "/" || c == "\\" { acc + 1 } else { acc }
        },
    )
}

/// Calculates matched positions of `path` with `query`.
///
/// First, this tries to match `query`, split by path separators into segments,
/// against consecutive components of `path` as contiguous substrings from the
/// leaf side. If no such match is found, this falls back to searching for
/// characters of `query` in `path` from the right one by one.
// On Windows `normalize_query` returns an owned `String`, so `&normalized` is
// required; on other platforms it is already a `&str` and the borrow is redundant.
#[cfg_attr(not(target_os = "windows"), allow(clippy::needless_borrow))]
fn positions_from(query: &str, path: &str) -> Option<Vec<usize>> {
    let normalized = normalize_query(query);
    if normalized.is_empty() {
        return Some(Vec::new());
    }
    if let Some(positions) = positions_from_components(&normalized, path) {
        return Some(positions);
    }
    // The fallback below keeps the historical ASCII-only case folding, while
    // the component matching above folds Unicode case via `to_lowercase`.
    let mut positions: VecDeque<usize> = VecDeque::with_capacity(normalized.len());
    for q in normalized.graphemes(true).rev() {
        let end = if let Some(pos) = positions.front() {
            *pos
        } else {
            path.len()
        };
        let target = &path[..end];
        let pos = target
            .grapheme_indices(true)
            .rfind(|(_idx, s)| q.eq_ignore_ascii_case(s))
            .map(|(idx, _)| idx)?;
        positions.push_front(pos);
    }
    Some(positions.into())
}

/// Calculates matched positions of `path` with `query` by matching each
/// segment of `query` (split by path separators) against a consecutive window
/// of path components as a case-insensitive contiguous substring.
///
/// The window is searched from the leaf side, and the leftmost occurrence is
/// preferred within each component. Any empty segment (leading or trailing,
/// e.g. from `"src/"` or `"/src"`) is dropped, so the query matches any
/// component containing `src` rather than being anchored to a component start.
/// Returns `None` if `query` contains only separators or no window of
/// components contains the query segments.
fn positions_from_components(query: &str, path: &str) -> Option<Vec<usize>> {
    let query_segments: Vec<&str> = split_components(query).collect();
    let path_components: Vec<(usize, &str)> = split_components_with_start(path);
    if query_segments.is_empty() || query_segments.len() > path_components.len() {
        return None;
    }

    let window_count = path_components.len() - query_segments.len();
    for window_start in (0..=window_count).rev() {
        let mut positions = Vec::with_capacity(query.len());
        let mut found = true;
        for (i, segment) in query_segments.iter().enumerate() {
            let (component_start, component) = path_components[window_start + i];
            match find_substring(segment, component) {
                Some((begin, end)) => {
                    positions.extend(
                        component
                            .grapheme_indices(true)
                            .filter(|(idx, _)| *idx >= begin && *idx < end)
                            .map(|(idx, _)| component_start + idx),
                    );
                }
                None => {
                    found = false;
                    break;
                }
            }
        }
        if found {
            return Some(positions);
        }
    }
    None
}

/// Finds the leftmost occurrence of `query` in `component` as a contiguous
/// substring, comparing graphemes case-insensitively. Returns the byte range
/// of the occurrence, or `None` if `query` does not appear in `component`.
fn find_substring(query: &str, component: &str) -> Option<(usize, usize)> {
    let query_lower: Vec<String> = query.graphemes(true).map(|g| g.to_lowercase()).collect();
    let graphemes: Vec<(usize, &str, String)> = component
        .grapheme_indices(true)
        .map(|(idx, g)| (idx, g, g.to_lowercase()))
        .collect();
    if query_lower.len() > graphemes.len() {
        return None;
    }

    for start in 0..=graphemes.len() - query_lower.len() {
        let matched = query_lower
            .iter()
            .enumerate()
            .all(|(i, q)| graphemes[start + i].2 == *q);
        if matched {
            let begin = graphemes[start].0;
            let end = graphemes
                .get(start + query_lower.len())
                .map_or(component.len(), |(idx, _, _)| *idx);
            return Some((begin, end));
        }
    }
    None
}

/// Splits `path` by path separators, skipping empty components.
fn split_components(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '\\']).filter(|s| !s.is_empty())
}

/// Splits `path` by path separators, yielding each non-empty component along
/// with its byte offset in `path`.
fn split_components_with_start(path: &str) -> Vec<(usize, &str)> {
    let mut components = Vec::new();
    let mut start = 0;
    for (idx, c) in path.char_indices() {
        if c == '/' || c == '\\' {
            if idx > start {
                components.push((start, &path[start..idx]));
            }
            start = idx + c.len_utf8();
        }
    }
    if start < path.len() {
        components.push((start, &path[start..]));
    }
    components
}

/// Returns the width in terminal columns
fn width_of(path: &str) -> usize {
    path.width_cjk()
}

fn chunks_from(path: &str, positions: &[usize], max_width: usize) -> Vec<Chunk> {
    let mut offset = 0;
    if width_of(path) > max_width {
        let max_width = max_width.saturating_sub(3); // NOTE: `...` requires 3 columns.
        let mut accum = 0;
        for (idx, s) in path.grapheme_indices(true).rev() {
            accum += s.width_cjk();
            if accum > max_width {
                break;
            }
            offset = idx;
        }
    }

    // NOTE: Allocate more capacity than the actual number of chunks.
    let mut chunks: Vec<Chunk> = Vec::with_capacity(path.len() / 2);
    if offset > 0 {
        chunks.push(Chunk {
            value: String::from("..."),
            matched: false,
        })
    }
    let grapheme_indices = path.grapheme_indices(true);
    for (idx, s) in grapheme_indices {
        if idx < offset {
            continue;
        }
        let matched = positions.contains(&idx);
        match chunks.last_mut() {
            Some(chunk) if chunk.matched == matched => {
                chunk.value.push_str(s);
            }
            Some(_) => chunks.push(Chunk {
                value: s.to_string(),
                matched,
            }),
            None => chunks.push(Chunk {
                value: s.to_string(),
                matched,
            }),
        }
    }
    chunks
}

#[cfg(target_os = "windows")]
fn normalize_query(query: &str) -> String {
    // NOTE: Forward slashes are not allowed in a filename, so this replacing is supposed to work.
    //       See https://docs.microsoft.com/en-us/windows/win32/fileio/naming-a-file#naming-conventions
    query.replace('/', "\\")
}

#[cfg(not(target_os = "windows"))]
fn normalize_query(query: &str) -> &str {
    query
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn new(query: &str, starting_point: &str, absolute: &str) -> MatchedPath {
        MatchedPath::new(query, starting_point, absolute).unwrap()
    }

    fn assert_chunks_eq_relative(path: MatchedPath, max_width: usize) {
        let chunks: String = path
            .relative_chunks(max_width)
            .iter()
            .map(|c| c.value.clone())
            .collect::<Vec<String>>()
            .join("");
        assert_eq!(chunks, path.relative)
    }

    #[test]
    fn returns_new_instance() {
        assert_eq!(
            new("abc.txt", "/", "/abc/abc/abc.txt"),
            MatchedPath {
                absolute: String::from("/abc/abc/abc.txt"),
                relative: String::from("abc/abc/abc.txt"),
                absolute_positions: vec![9, 10, 11, 12, 13, 14, 15],
                relative_positions: vec![8, 9, 10, 11, 12, 13, 14],
                depth: 2,
                level: MatchLevel::Exact,
            },
        );
        assert_eq!(
            new("", "/", "/abc/abc/abc.txt"),
            MatchedPath {
                absolute: String::from("/abc/abc/abc.txt"),
                relative: String::from("abc/abc/abc.txt"),
                absolute_positions: vec![],
                relative_positions: vec![],
                depth: 2,
                level: MatchLevel::Approximate,
            },
        );
        assert_eq!(
            new("abc", "/", "/abc/abc/abc.txt"),
            MatchedPath {
                absolute: String::from("/abc/abc/abc.txt"),
                relative: String::from("abc/abc/abc.txt"),
                absolute_positions: vec![9, 10, 11],
                relative_positions: vec![8, 9, 10],
                depth: 2,
                level: MatchLevel::Exact,
            },
        );
        assert_eq!(
            new(
                "tem",
                "C:\\Documents",
                "C:\\Documents\\Newsletters\\Summer2018.pdf"
            ),
            MatchedPath {
                absolute: String::from("C:\\Documents\\Newsletters\\Summer2018.pdf"),
                relative: String::from("Newsletters\\Summer2018.pdf"),
                absolute_positions: vec![20, 21, 28],
                relative_positions: vec![7, 8, 15],
                depth: 1,
                level: MatchLevel::Approximate,
            },
        );
        assert_eq!(
            new("foo☕t", "\\Folder\\", "\\Folder\\foo\\bar\\☕.txt"),
            MatchedPath {
                absolute: String::from("\\Folder\\foo\\bar\\☕.txt"),
                relative: String::from("foo\\bar\\☕.txt"),
                absolute_positions: vec![8, 9, 10, 16, 22],
                relative_positions: vec![0, 1, 2, 8, 14],
                depth: 2,
                level: MatchLevel::Approximate,
            },
        );
        assert_eq!(
            new("a̐éö̲", "/", "/abc/Aa̐Béö̲.txt"),
            MatchedPath {
                absolute: String::from("/abc/Aa̐Béö̲.txt"),
                relative: String::from("abc/Aa̐Béö̲.txt"),
                absolute_positions: vec![6, 10, 13],
                relative_positions: vec![5, 9, 12],
                depth: 1,
                level: MatchLevel::Approximate,
            },
        );
        assert_eq!(
            new("err", "/", "/src/error.rs"),
            MatchedPath {
                absolute: String::from("/src/error.rs"),
                relative: String::from("src/error.rs"),
                absolute_positions: vec![5, 6, 7],
                relative_positions: vec![4, 5, 6],
                depth: 1,
                level: MatchLevel::Exact,
            },
        );
        assert_eq!(
            new("ERR", "/", "/src/error.rs"),
            MatchedPath {
                absolute: String::from("/src/error.rs"),
                relative: String::from("src/error.rs"),
                absolute_positions: vec![5, 6, 7],
                relative_positions: vec![4, 5, 6],
                depth: 1,
                level: MatchLevel::Exact,
            },
        );
        assert_eq!(
            new("or.r", "/", "/src/error.rs"),
            MatchedPath {
                absolute: String::from("/src/error.rs"),
                relative: String::from("src/error.rs"),
                absolute_positions: vec![8, 9, 10, 11],
                relative_positions: vec![7, 8, 9, 10],
                depth: 1,
                level: MatchLevel::Partial,
            },
        );
        assert_eq!(
            new("err", "C:\\src", "C:\\src\\error.rs"),
            MatchedPath {
                absolute: String::from("C:\\src\\error.rs"),
                relative: String::from("error.rs"),
                absolute_positions: vec![7, 8, 9],
                relative_positions: vec![0, 1, 2],
                depth: 0,
                level: MatchLevel::Partial,
            },
        );
        assert_eq!(
            new("err", "/", "/error/src.rs"),
            MatchedPath {
                absolute: String::from("/error/src.rs"),
                relative: String::from("error/src.rs"),
                absolute_positions: vec![1, 2, 3],
                relative_positions: vec![0, 1, 2],
                depth: 1,
                level: MatchLevel::Partial,
            },
        );
        assert_eq!(
            new("err", "/", "/err-err.txt"),
            MatchedPath {
                absolute: String::from("/err-err.txt"),
                relative: String::from("err-err.txt"),
                absolute_positions: vec![1, 2, 3],
                relative_positions: vec![0, 1, 2],
                depth: 0,
                level: MatchLevel::Partial,
            },
        );
        assert_eq!(
            new("src/s", "/", "/src/screen.rs"),
            MatchedPath {
                absolute: String::from("/src/screen.rs"),
                relative: String::from("src/screen.rs"),
                absolute_positions: vec![1, 2, 3, 5],
                relative_positions: vec![0, 1, 2, 4],
                depth: 1,
                level: MatchLevel::Partial,
            },
        );
        assert_eq!(
            new("models/user", "/", "/src/MODELS/USER.rs"),
            MatchedPath {
                absolute: String::from("/src/MODELS/USER.rs"),
                relative: String::from("src/MODELS/USER.rs"),
                absolute_positions: vec![5, 6, 7, 8, 9, 10, 12, 13, 14, 15],
                relative_positions: vec![4, 5, 6, 7, 8, 9, 11, 12, 13, 14],
                depth: 2,
                level: MatchLevel::Exact,
            },
        );
        assert_eq!(
            new("/src/err", "/", "/src/error.rs"),
            MatchedPath {
                absolute: String::from("/src/error.rs"),
                relative: String::from("src/error.rs"),
                absolute_positions: vec![1, 2, 3, 5, 6, 7],
                relative_positions: vec![0, 1, 2, 4, 5, 6],
                depth: 1,
                level: MatchLevel::Approximate,
            },
        );
        assert_eq!(
            new("ac", "/", "/abc.txt"),
            MatchedPath {
                absolute: String::from("/abc.txt"),
                relative: String::from("abc.txt"),
                absolute_positions: vec![1, 3],
                relative_positions: vec![0, 2],
                depth: 0,
                level: MatchLevel::Approximate,
            },
        );
        assert!(MatchedPath::new("a/b/c", "/", "/a/b.txt").is_none());
    }

    #[test]
    fn chunks_do_not_underflow_for_small_widths() {
        assert_chunks_eq_relative(new("abc", "/home", "/home/abc.txt"), 0);
        assert_chunks_eq_relative(new("abc", "/home", "/home/abc.txt"), 1);
        assert_chunks_eq_relative(new("abc", "/home", "/home/abc.txt"), 2);
    }

    #[test]
    fn joined_chunks_are_equal_to_relative() {
        assert_chunks_eq_relative(new("abc", "/home", "/home/abc.txt"), 30);
        assert_chunks_eq_relative(new("sbc", "/", "/home/src/abc.txt"), 30);
        assert_chunks_eq_relative(new("☕lover", "/", "/Docs/☕/level/oh/version.txt"), 30);
        assert_chunks_eq_relative(new("passwd", "/etc", "/etc/passwd"), 30);
    }

    #[test]
    fn returns_absolute() {
        let path = new("abc", "/home", "/home/abc.txt");
        assert_eq!(path.absolute(), "/home/abc.txt");
    }

    #[test]
    fn returns_relative() {
        let path = new("abc", "/home", "/home/abc.txt");
        assert_eq!(path.relative(), "abc.txt");
    }

    #[test]
    fn names_the_match_level() {
        assert_eq!(MatchLevel::Exact.as_str(), "exact");
        assert_eq!(MatchLevel::Partial.as_str(), "partial");
        assert_eq!(MatchLevel::Approximate.as_str(), "approximate");
    }

    #[test]
    fn exposes_ranking_details() {
        let path = new("err", "/", "/src/error.rs");
        assert_eq!(path.level().as_str(), "exact");
        assert_eq!(path.distance(), 2);
        assert_eq!(path.depth(), 1);
        assert_eq!(path.relative_positions(), &[4, 5, 6]);
    }

    #[test]
    fn returns_truncated_absolute() {
        let path = new("abc", "/home", "/home/☕/special/test/bar/🚞/abc.txt");
        assert_eq!(
            path.truncated_absolute(100),
            "/home/☕/special/test/bar/🚞/abc.txt"
        );

        let path = new("abc", "/home", "/home/☕/special/test/bar/🚞/abc.txt");
        assert_eq!(path.truncated_absolute(20), "...st/bar/🚞/abc.txt");
    }

    #[test]
    fn returns_truncated_relative() {
        let path = new("abc", "/home", "/home/☕/special-test-bar-🚞-abc.txt");
        assert_eq!(
            path.truncated_relative(100),
            "☕/special-test-bar-🚞-abc.txt"
        );

        let path = new("abc", "/home", "/home/☕/special-test-bar-🚞-abc.txt");
        assert_eq!(path.truncated_relative(20), "...st-bar-🚞-abc.txt");
    }

    #[test]
    fn returns_absolute_chunks() {
        assert_eq!(
            new("foo.txt", "/", "/foo/abc/foo.txt").absolute_chunks(30),
            vec![
                Chunk {
                    value: String::from("/foo/abc/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("foo.txt"),
                    matched: true,
                },
            ],
        );
        assert_eq!(
            new("abc.txt", "/", "/morning/morning/abc.txt").absolute_chunks(30),
            vec![
                Chunk {
                    value: String::from("/morning/morning/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("abc.txt"),
                    matched: true,
                },
            ],
        );
        assert_eq!(
            new(
                "gs",
                "C:\\Downloads",
                "C:\\Downloads\\Final\\Porting\\Special2019.pdf"
            )
            .absolute_chunks(28),
            vec![
                Chunk {
                    value: String::from("...l\\Portin"),
                    matched: false,
                },
                Chunk {
                    value: String::from("g"),
                    matched: true,
                },
                Chunk {
                    value: String::from("\\"),
                    matched: false,
                },
                Chunk {
                    value: String::from("S"),
                    matched: true,
                },
                Chunk {
                    value: String::from("pecial2019.pdf"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new("👩‍🔬🗑", "C:\\", "C:\\Documents\\👩‍🔬\\🦑\\abcde\\🗑🌍.txt").absolute_chunks(24),
            vec![
                Chunk {
                    value: String::from("...s\\"),
                    matched: false
                },
                Chunk {
                    value: String::from("👩‍🔬"),
                    matched: true
                },
                Chunk {
                    value: String::from("\\🦑\\abcde\\"),
                    matched: false
                },
                Chunk {
                    value: String::from("🗑"),
                    matched: true
                },
                Chunk {
                    value: String::from("🌍.txt"),
                    matched: false
                }
            ]
        );
        assert_eq!(
            new("err", "/", "/src/error.rs").absolute_chunks(30),
            vec![
                Chunk {
                    value: String::from("/src/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("err"),
                    matched: true,
                },
                Chunk {
                    value: String::from("or.rs"),
                    matched: false,
                },
            ],
        );
    }

    #[test]
    fn returns_relative_chunks() {
        assert_eq!(
            new("abc.txt", "/", "/abc/abc/abc.txt").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("abc/abc/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("abc.txt"),
                    matched: true,
                },
            ],
        );
        assert_eq!(
            new("abc", "/", "/abc/abc/abc.txt").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("abc/abc/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("abc"),
                    matched: true,
                },
                Chunk {
                    value: String::from(".txt"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new(
                "tem",
                "C:\\Documents",
                "C:\\Documents\\Newsletters\\Summer2018.pdf"
            )
            .relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("Newslet"),
                    matched: false,
                },
                Chunk {
                    value: String::from("te"),
                    matched: true,
                },
                Chunk {
                    value: String::from("rs\\Sum"),
                    matched: false,
                },
                Chunk {
                    value: String::from("m"),
                    matched: true,
                },
                Chunk {
                    value: String::from("er2018.pdf"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new("foo☕t", "\\Folder\\", "\\Folder\\foo\\bar\\☕.txt").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("foo"),
                    matched: true,
                },
                Chunk {
                    value: String::from("\\bar\\"),
                    matched: false,
                },
                Chunk {
                    value: String::from("☕"),
                    matched: true,
                },
                Chunk {
                    value: String::from(".tx"),
                    matched: false,
                },
                Chunk {
                    value: String::from("t"),
                    matched: true,
                },
            ],
        );
        assert_eq!(
            new("a̐éö̲", "/", "/abc/Aa̐Béö̲.txt").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("abc/A"),
                    matched: false,
                },
                Chunk {
                    value: String::from("a̐"),
                    matched: true,
                },
                Chunk {
                    value: String::from("B"),
                    matched: false,
                },
                Chunk {
                    value: String::from("éö̲"),
                    matched: true,
                },
                Chunk {
                    value: String::from(".txt"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new("☕.txt", "/", "/abc/☕/abc/☕.txt").relative_chunks(15),
            vec![
                Chunk {
                    value: String::from(".../abc/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("☕.txt"),
                    matched: true,
                },
            ],
        );
        assert_eq!(
            new("👩‍🔬☕", "C:\\", "C:\\Documents\\👩‍🔬\\🦑\\abcde\\☕🌍.txt").relative_chunks(24),
            vec![
                Chunk {
                    value: String::from("...\\"),
                    matched: false,
                },
                Chunk {
                    value: String::from("👩‍🔬"),
                    matched: true,
                },
                Chunk {
                    value: String::from("\\🦑\\abcde\\"),
                    matched: false,
                },
                Chunk {
                    value: String::from("☕"),
                    matched: true,
                },
                Chunk {
                    value: String::from("🌍.txt"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new("err", "/", "/src/error.rs").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("src/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("err"),
                    matched: true,
                },
                Chunk {
                    value: String::from("or.rs"),
                    matched: false,
                },
            ],
        );
        assert_eq!(
            new("models/user", "/", "/src/MODELS/USER.rs").relative_chunks(30),
            vec![
                Chunk {
                    value: String::from("src/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("MODELS"),
                    matched: true,
                },
                Chunk {
                    value: String::from("/"),
                    matched: false,
                },
                Chunk {
                    value: String::from("USER"),
                    matched: true,
                },
                Chunk {
                    value: String::from(".rs"),
                    matched: false,
                },
            ],
        );
    }

    #[test]
    fn distance() {
        assert_eq!(new("abc", "/home", "/home/abc.txt").distance(), 2);
        assert_eq!(new("abc", "/home", "/home/a123bc.txt").distance(), 5);
        assert_eq!(new("foo.txt", "/home", "/home/ok/foo.txt").distance(), 6);
        assert_eq!(
            new("foo.txt", "/home", "/home/ok/f1o1o/ok.txt").distance(),
            11
        );
        assert_eq!(new("foo.txt", "/home", "/home/ok/foo/ok.txt").distance(), 9);
    }

    #[test]
    fn sort() {
        let mut given = vec![
            new("abc.txt", "/home", "/home/abc.txt"),
            new("abc.txt", "/home", "/home/a12bc.txt"),
            new("abc.txt", "/home", "/home/a123bc.txt"),
            new("abc.txt", "/home", "/home/abc/cat.txt"),
            new("abc.txt", "/home", "/home/abc/src/abc.txt"),
            new("abc.txt", "/home", "/home/src/abc.txt"),
            new("abc.txt", "/home", "/home/src/n1/n2/aXbc.txt"),
            new("abc.txt", "/home", "/home/src/n1/n2/Foo-aXbc.txt"),
            new("abc.txt", "/home", "/home/src/n1/n2/Foo-aXbXc.txt"),
            new("abc.txt", "/home", "/home/src/n1/n2/abc.txt"),
            new("abc.txt", "/home", "/home/lib/abc!.txt"),
        ];
        given.sort();
        assert_eq!(
            given,
            vec![
                new("abc.txt", "/home", "/home/abc.txt"),
                new("abc.txt", "/home", "/home/src/abc.txt"),
                new("abc.txt", "/home", "/home/abc/src/abc.txt"),
                new("abc.txt", "/home", "/home/src/n1/n2/abc.txt"),
                new("abc.txt", "/home", "/home/lib/abc!.txt"),
                new("abc.txt", "/home", "/home/src/n1/n2/Foo-aXbc.txt"),
                new("abc.txt", "/home", "/home/src/n1/n2/aXbc.txt"),
                new("abc.txt", "/home", "/home/a12bc.txt"),
                new("abc.txt", "/home", "/home/src/n1/n2/Foo-aXbXc.txt"),
                new("abc.txt", "/home", "/home/a123bc.txt"),
                new("abc.txt", "/home", "/home/abc/cat.txt"),
            ],
        );
    }

    #[test]
    fn matches_contiguous_substring_of_a_component() {
        assert_eq!(
            positions_from_components("err", "src/error.rs"),
            Some(vec![4, 5, 6])
        );
    }

    #[test]
    fn prefers_the_first_occurrence_in_a_component() {
        assert_eq!(
            positions_from_components("err", "err-err.txt"),
            Some(vec![0, 1, 2])
        );
    }

    #[test]
    fn matches_query_segments_to_consecutive_components() {
        assert_eq!(
            positions_from_components("models/user", "src/MODELS/USER.rs"),
            Some(vec![4, 5, 6, 7, 8, 9, 11, 12, 13, 14])
        );
    }

    #[test]
    fn ignores_case_of_the_leaf() {
        assert_eq!(
            positions_from_components("ERR", "src/error.rs"),
            Some(vec![4, 5, 6])
        );
    }

    #[test]
    fn matches_a_grapheme_in_a_leaf() {
        assert_eq!(
            positions_from_components("☕.txt", "abc/☕/abc/☕.txt"),
            Some(vec![12, 15, 16, 17, 18])
        );
        assert_eq!(positions_from_components("é", "bé.txt"), Some(vec![1]));
    }

    #[test]
    fn returns_none_when_no_component_contains_the_query() {
        assert_eq!(positions_from_components("abcdef", "ab.txt"), None);
        assert_eq!(positions_from_components("tb", "a/b.txt"), None);
        assert_eq!(positions_from_components("a/b/c", "a/b.txt"), None);
    }

    #[test]
    fn returns_none_for_a_separator_only_query() {
        assert_eq!(positions_from_components("/", "a/b.txt"), None);
        assert_eq!(positions_from_components("\\", "a/b.txt"), None);
    }

    #[test]
    fn falls_back_to_scattered_match_for_a_separator_query() {
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            positions_from(
                &format!("ab{}c", sep),
                &format!("a{}b{}c{}d.txt", sep, sep, sep)
            ),
            Some(vec![0, 2, 3, 4])
        );
    }

    #[test]
    fn component_splitting_is_consistent() {
        for path in ["", "/a/b.txt", "a\\b\\c", "src/error.rs", "a//b///", "/"] {
            let with_start: Vec<&str> = split_components_with_start(path)
                .into_iter()
                .map(|(_, c)| c)
                .collect();
            let simple: Vec<&str> = split_components(path).collect();
            assert_eq!(with_start, simple);
        }
    }
}
