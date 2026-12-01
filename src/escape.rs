/// Removes control characters and Unicode bidirectional format characters so
/// that untrusted text cannot inject terminal escape sequences or reorder the
/// rendered text.
pub(crate) fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && !is_bidi_format(c))
        .collect()
}

/// Escapes characters that would break line-oriented output or inject terminal
/// control sequences.
///
/// Plain output is line-based, so a newline in a filename must not split the
/// record. Other control characters and bidirectional format characters are
/// escaped so that printing a path to a terminal cannot drive it. Printable
/// characters, including the path separator on every platform, pass through
/// unchanged.
pub(crate) fn escape_control(s: &str) -> String {
    let mut escaped = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\u{2028}' | '\u{2029}' => escaped.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c if c.is_control() || is_bidi_format(c) => {
                escaped.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => escaped.push(c),
        }
    }
    escaped
}

/// Escapes characters that a JSON serializer may leave raw but that can drive
/// a terminal or split a line in a Unicode-aware consumer.
///
/// The input is serialized JSON text. JSON syntax is ASCII, so these
/// characters can only occur inside string values; replacing them with a
/// `\uXXXX` escape preserves the value for a JSON parser. The input must be
/// compact JSON: pretty-printed whitespace is syntax, not data, and would be
/// escaped too.
pub(crate) fn escape_json_controls(s: &str) -> String {
    let mut escaped = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() || is_bidi_format(c) || matches!(c, '\u{2028}' | '\u{2029}') {
            escaped.push_str(&format!("\\u{:04x}", c as u32));
        } else {
            escaped.push(c);
        }
    }
    escaped
}

fn is_bidi_format(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_control_characters() {
        assert_eq!(sanitize("hello"), "hello");
        assert_eq!(sanitize("a\x1bb"), "ab"); // ESC stripped
        assert_eq!(sanitize("a\x07b"), "ab"); // BEL stripped
        assert_eq!(sanitize("a\u{9b}b"), "ab"); // C1 CSI stripped
        assert_eq!(sanitize("a\u{7f}b"), "ab"); // DEL stripped
    }

    #[test]
    fn sanitize_strips_bidi_format_characters() {
        assert_eq!(sanitize("a\u{202e}b"), "ab"); // RLO stripped
        assert_eq!(sanitize("a\u{2066}b"), "ab"); // LRI stripped
        assert_eq!(sanitize("a\u{061c}b"), "ab"); // ALM stripped
    }

    #[test]
    fn escape_control_escapes_line_breaks_and_control_characters() {
        assert_eq!(escape_control("a\nb\rc\td"), "a\\nb\\rc\\td");
        assert_eq!(escape_control("a\x1bb"), "a\\u{1b}b");
        assert_eq!(escape_control("a\u{9b}b"), "a\\u{9b}b");
        assert_eq!(escape_control("a\u{202e}b"), "a\\u{202e}b");
        assert_eq!(
            escape_control("a\u{2028}b\u{2029}c"),
            "a\\u{2028}b\\u{2029}c"
        );
    }

    #[test]
    fn escape_control_keeps_printable_characters() {
        assert_eq!(escape_control("src/error.rs"), "src/error.rs");
        assert_eq!(escape_control("C:\\src\\error.rs"), "C:\\src\\error.rs");
    }

    #[test]
    fn escape_json_controls_escapes_unsafe_characters() {
        assert_eq!(
            escape_json_controls("{\"a\":\"x\u{9b}y\"}"),
            "{\"a\":\"x\\u009by\"}"
        );
        assert_eq!(
            escape_json_controls("{\"a\":\"x\u{2028}y\"}"),
            "{\"a\":\"x\\u2028y\"}"
        );
        assert_eq!(
            escape_json_controls("{\"a\":\"x\u{202e}y\"}"),
            "{\"a\":\"x\\u202ey\"}"
        );
        assert_eq!(
            escape_json_controls("{\"a\":\"x\u{7f}y\"}"),
            "{\"a\":\"x\\u007fy\"}"
        );
    }

    #[test]
    fn escape_json_controls_keeps_json_syntax() {
        assert_eq!(
            escape_json_controls("{\"a\":\"☕\",\"b\":[1,2]}"),
            "{\"a\":\"☕\",\"b\":[1,2]}"
        );
    }
}
