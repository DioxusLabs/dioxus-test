//! Extraction of string items from a serialized CSS `content` value.
//!
//! This mirrors the subset Blitz uses for generated content: string items are concatenated, other
//! functions are skipped, and items after the top-level `/` alternative separator are excluded.

use std::{iter::Peekable, str::Chars};

pub(crate) fn quoted_content(content: &str) -> Option<String> {
    let mut chars = content.chars().peekable();
    let mut output = String::new();
    let mut found_string = false;
    while let Some(character) = chars.next() {
        match character {
            '/' => break,
            '\'' | '"' => {
                output.push_str(&read_string(&mut chars, character));
                found_string = true;
            }
            character if is_identifier(character) => {
                while chars.peek().is_some_and(|next| is_identifier(*next)) {
                    chars.next();
                }
                if chars.peek() == Some(&'(') {
                    chars.next();
                    skip_function(&mut chars);
                }
            }
            _ => {}
        }
    }
    found_string.then_some(output)
}

fn is_identifier(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '-' | '_')
}

fn read_string(chars: &mut Peekable<Chars<'_>>, quote: char) -> String {
    let mut output = String::new();
    while let Some(character) = chars.next() {
        match character {
            character if character == quote => break,
            '\\' => {
                if let Some(escaped) = read_escape(chars) {
                    output.push(escaped);
                }
            }
            '\n' | '\r' | '\u{000c}' => break,
            character => output.push(character),
        }
    }
    output
}

/// Reads one CSS escape. `None` is an escaped line continuation, which produces no character.
fn read_escape(chars: &mut Peekable<Chars<'_>>) -> Option<char> {
    let first = chars.next()?;
    if first.is_ascii_hexdigit() {
        let mut value = first.to_digit(16)?;
        for _ in 1..6 {
            let Some(next) = chars.peek().and_then(|character| character.to_digit(16)) else {
                break;
            };
            value = value * 16 + next;
            chars.next();
        }
        if chars
            .peek()
            .is_some_and(|character| character.is_whitespace())
        {
            let whitespace = chars.next().unwrap();
            if whitespace == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
        }
        return Some(if value == 0 {
            char::REPLACEMENT_CHARACTER
        } else {
            char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
        });
    }
    match first {
        '\n' | '\u{000c}' => None,
        '\r' => {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            None
        }
        character => Some(character),
    }
}

fn skip_function(chars: &mut Peekable<Chars<'_>>) {
    let mut depth = 1;
    while let Some(character) = chars.next() {
        match character {
            '\'' | '"' => {
                read_string(chars, character);
            }
            '\\' => {
                read_escape(chars);
            }
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::quoted_content;

    #[dioxus_test::test]
    fn concatenates_strings_and_skips_functions() {
        assert_eq!(
            quoted_content(r#""one" 'two' counter(item) attr(data-label)"#).as_deref(),
            Some("onetwo")
        );
        assert_eq!(quoted_content("counter(item)"), None);
    }

    #[dioxus_test::test]
    fn reads_hex_and_simple_escapes() {
        assert_eq!(quoted_content(r#""a\a b""#).as_deref(), Some("a\nb"));
        assert_eq!(quoted_content(r#""a\62 c""#).as_deref(), Some("abc"));
        assert_eq!(quoted_content(r#""a\"b""#).as_deref(), Some("a\"b"));
    }

    #[dioxus_test::test]
    fn excludes_alternative_content_after_a_top_level_slash() {
        assert_eq!(
            quoted_content(r#""Actual" / "Alternative""#).as_deref(),
            Some("Actual")
        );
        assert_eq!(quoted_content(r#""a/b" "c""#).as_deref(), Some("a/bc"));
    }

    #[dioxus_test::test]
    fn does_not_read_quoted_arguments_inside_functions() {
        assert_eq!(
            quoted_content(r#"attr(data-label, "fallback") "actual""#).as_deref(),
            Some("actual")
        );
    }
}
