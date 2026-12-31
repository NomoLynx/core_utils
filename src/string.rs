/// Utility functions for string manipulation and processing.

/// Converts a string to a boolean value.
/// Recognizes "y", "yes", "true" as true, and "n", "no", "false" as false.
/// Any other value defaults to false.
pub fn string_to_bool(str: &str) -> bool {
    parse_bool(str).unwrap_or(false)
}

/// Parses common textual boolean values, returning `None` for unknown text.
pub fn parse_bool(input: &str) -> Option<bool> {
    match input.to_lowercase().trim() {
        "y" | "yes" | "true" | "1" => Some(true),
        "n" | "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// Generates a string with escape sequences for special characters like newline, tab, and quotes.
///
/// Examples:
/// - `"Hello\nWorld"` -> `"Hello\\nWorld"`
/// - `"Tab\tCharacter"` -> `"Tab\\tCharacter"`
/// - `"Quote\"Test"` -> `"Quote\\\"Test"`
pub fn generate_escape_string(s: &str) -> String {
    let mut result = String::new();
    for c in s.chars() {
        match c {
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            '\\' => result.push_str("\\\\"),
            '\"' => result.push_str("\\\""),
            '\'' => result.push_str("\\'"),
            _ => result.push(c),
        }
    }
    result
}

/// Normalizes enum lookup keys by removing non-alphanumeric characters and
/// lowercasing the remaining text.
///
/// Examples:
/// - `"a.b"` -> `"ab"`
/// - `"A-B_C"` -> `"abc"`
pub fn normalize_enum_lookup_key(s: &str) -> String {
    s.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

/// Converts an input string into any enum-like value using a normalized lookup key.
///
/// This helper first applies [`normalize_enum_lookup_key`], then calls `lookup`
/// with the normalized key. Return `None` from `lookup` when the key does not
/// map to a value.
pub fn enum_from_normalized_lookup<E>(
    input: &str,
    mut lookup: impl FnMut(&str) -> Option<E>,
) -> Option<E> {
    let key = normalize_enum_lookup_key(input);
    if key.is_empty() {
        return None;
    }
    lookup(&key)
}

/// GNU ELF version hash function used for strings like "GLIBC_2.2.5".
pub fn vna_hash(version: &str) -> u32 {
    let mut h: u32 = 0;
    for b in version.bytes() {
        h = h.wrapping_shl(4).wrapping_add(b as u32);
        let g = h & 0xF0000000;
        if g != 0 {
            h ^= g.wrapping_shr(24);
        }
        h &= !g;
    }

    h
}

/// Sanitizes a string to be a valid symbol by replacing non-alphanumeric characters with underscores.
/// If the resulting string is empty, it returns "sym".
/// If the resulting string starts with a digit, it prepends an underscore.
pub fn sanitize_symbol(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }

    if out.is_empty() {
        return "sym".to_string();
    }

    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("_{}", out)
    } else {
        out
    }
}

/// Make text safe inside a quoted Mermaid label, and cap its length.
pub fn escape_mermaid_label(s: &str) -> String {
    const MAX: usize = 40;
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= MAX {
            out.push('…');
            break;
        }
        match ch {
            '"' => out.push_str("#quot;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

pub fn is_i64(s: &str) -> bool {
    let s = s.trim();

    if s.is_empty() {
        return false;
    }

    let bytes = s.as_bytes();

    // Optional leading '-'
    let start = if bytes[0] == b'-' { 1 } else { 0 };

    if start == bytes.len() {
        return false;
    }

    // Digits only
    if !bytes[start..].iter().all(|b| b.is_ascii_digit()) {
        return false;
    }

    // Range check
    s.parse::<i64>().is_ok()
}

/// Capitalizes a string using one of two behaviors controlled by `first_alphabetic`:
/// - `false`: capitalize only the first character.
/// - `true`: capitalize the first alphabetic character (useful for identifier-like values).
///
/// Examples:
/// - `capitalize_first("hello", false)` -> `Hello`
/// - `capitalize_first("_my_type", true)` -> `_My_type`
pub fn capitalize_first(s: &str, first_alphabetic: bool) -> String {
    if s.is_empty() {
        return String::new();
    }

    if !first_alphabetic {
        let mut c = s.chars();
        return match c.next() {
            None => String::new(),
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        };
    }

    let first_alpha = s.char_indices().find(|(_, ch)| ch.is_alphabetic());

    match first_alpha {
        None => s.to_string(),
        Some((idx, ch)) => {
            let mut out = String::with_capacity(s.len());
            out.push_str(&s[..idx]);
            out.extend(ch.to_uppercase());
            out.push_str(&s[idx + ch.len_utf8()..]);
            out
        }
    }
}

/// Wrapper that capitalizes the first alphabetic character.
pub fn capitalize_first_identifier(s: &str) -> String {
    capitalize_first(s, true)
}

/// Removes leading and trailing double quotes from a string, after trimming whitespace.
pub fn remove_prefix_suffix_double_quote<S: AsRef<str>>(s: S) -> String {
    unquote(s.as_ref().trim()).to_string()
}

/// Removes exactly one matching pair of outer single or double quotes.
///
/// Unmatched quotes, whitespace, and inner content are left unchanged.
/// Accepts a string slice (or a borrowed `String`) without allocating.
///
/// ```
/// use core_utils::string::unquote;
///
/// assert_eq!(unquote("\"hello\""), "hello");
/// assert_eq!(unquote("'hello'"), "hello");
/// assert_eq!(unquote("\"hello'"), "\"hello'");
/// ```
pub fn unquote(input: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = input
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    input
}

/// Removes all matching outer pairs of single or double quotes.
///
/// Stops when the ends are not a matching quote pair. Unpaired quotes,
/// whitespace, and quotes within the remaining content are preserved.
/// Like [`unquote`], this returns a borrowed slice without allocating.
///
/// ```
/// use core_utils::string::unquote_all;
///
/// assert_eq!(unquote_all("\"\"\"hello\"\"\""), "hello");
/// assert_eq!(unquote_all("\"'hello'\""), "hello");
/// assert_eq!(unquote_all("\"\"hello\""), "\"hello");
/// assert_eq!(unquote_all("\"hello'"), "\"hello'");
/// ```
pub fn unquote_all(mut input: &str) -> &str {
    loop {
        let inner = unquote(input);
        if inner.len() == input.len() {
            return input;
        }
        input = inner;
    }
}

/// Replaces CRLF, LF, and standalone CR line endings with `replacement`.
pub fn replace_line_endings(input: &str, replacement: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                output.push_str(replacement);
            }
            '\n' => output.push_str(replacement),
            _ => output.push(ch),
        }
    }
    output
}

/// Normalizes CRLF and standalone CR line endings to LF.
pub fn normalize_line_endings(input: &str) -> String {
    replace_line_endings(input, "\n")
}

/// Removes trailing CR and LF characters from a line.
pub fn trim_line_endings(input: &str) -> &str {
    input.trim_end_matches(['\r', '\n'])
}

/// Removes a leading UTF-8 BOM character, if present.
pub fn strip_utf8_bom(input: &str) -> &str {
    input.strip_prefix('\u{feff}').unwrap_or(input)
}

/// Creates an indentation prefix for a depth, using `spaces_per_level` spaces.
pub fn indent_prefix(level: usize, spaces_per_level: usize) -> String {
    " ".repeat(level.saturating_mul(spaces_per_level))
}

/// Indents every line of `text` with the given indentation string.
/// Trailing newline characters are preserved.
pub fn indent_text(text: &str, indentation: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut output = String::with_capacity(text.len() + indentation.len());
    for line in text.split_inclusive('\n') {
        output.push_str(indentation);
        output.push_str(line);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_boolean_forms() {
        assert!(string_to_bool(" YES "));
        assert!(string_to_bool("1"));
        assert!(!string_to_bool(" false "));
        assert!(!string_to_bool("0"));
        assert!(!string_to_bool("unknown"));
        assert_eq!(parse_bool("true"), Some(true));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("unknown"), None);
    }

    #[test]
    fn removes_matching_outer_quotes() {
        assert_eq!(remove_prefix_suffix_double_quote("  \"hello\"  "), "hello");
        assert_eq!(remove_prefix_suffix_double_quote("'hello'"), "hello");
        assert_eq!(remove_prefix_suffix_double_quote("\"hello'"), "\"hello'");
    }

    #[test]
    fn removes_normalized_enum_lookup_punctuation() {
        assert_eq!(normalize_enum_lookup_key("A-B_C.d"), "abcd");
        assert_eq!(
            enum_from_normalized_lookup("Tree-Array", |key| match key {
                "treearray" => Some("matched"),
                _ => None,
            }),
            Some("matched")
        );
    }

    #[test]
    fn replaces_and_normalizes_line_endings() {
        assert_eq!(replace_line_endings("a\r\nb\rc\n", "#"), "a#b#c#");
        assert_eq!(normalize_line_endings("a\r\nb\rc"), "a\nb\nc");
        assert_eq!(trim_line_endings("text\r\n"), "text");
    }

    #[test]
    fn strips_utf8_bom() {
        assert_eq!(strip_utf8_bom("\u{feff}hello"), "hello");
        assert_eq!(strip_utf8_bom("hello"), "hello");
    }

    #[test]
    fn creates_indentation() {
        assert_eq!(indent_prefix(3, 2), "      ");
        assert_eq!(indent_text("a\nb\n", "  "), "  a\n  b\n");
        assert_eq!(indent_text("", "  "), "");
    }
}
