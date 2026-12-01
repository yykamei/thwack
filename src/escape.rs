/// Removes control characters and Unicode bidirectional format characters so
/// that untrusted text cannot inject terminal escape sequences or reorder the
/// rendered text.
pub(crate) fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && !is_bidi_format(c))
        .collect()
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
}
