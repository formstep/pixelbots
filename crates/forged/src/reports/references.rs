//! Publication policy while chat has no audience-safe picture reference.
//!
//! No URI schemes with targets (not just web URLs), paths, link/image/HTML
//! syntax, hostnames or filename-shaped tokens. Numbers in ordinary decimal
//! prose are not references. This grants no access and resolves no URL.

/// Refuse the whole optional reply if it tries to introduce a reference.
pub(super) fn plain(text: &str) -> bool {
    text.split_whitespace().all(|word| !reference(word))
}

fn reference(word: &str) -> bool {
    // Every supported link/image form needs one of these delimiters; path
    // separators are refused even without a scheme or filename extension.
    if word.contains(['/', '\\', '[', ']', '<', '>', '`']) || scheme(word) {
        return true;
    }
    let dotted = word.char_indices().any(|(at, c)| {
        matches!(c, '.' | '。' | '．' | '｡')
            && word[at + c.len_utf8()..].starts_with(char::is_alphanumeric)
    });
    dotted && !decimal(word)
}

/// A URI scheme is ASCII letters followed by letters, digits, +, - or .,
/// then ':' and a non-whitespace target. Delimiters around it don't hide it.
fn scheme(word: &str) -> bool {
    word.match_indices(':').any(|(at, _)| {
        if word[at + 1..].is_empty() {
            return false; // An ordinary prose label, such as "Progress:".
        }
        let scheme = word[..at]
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '+' | '-' | '.'))
            .next()
            .unwrap_or_default();
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
    })
}

/// Signed decimal numbers, optionally inside prose punctuation, with a
/// currency/percentage mark. Multiple dots remain host/filename-shaped.
fn decimal(word: &str) -> bool {
    let number = word
        .trim_matches(['(', ')', '{', '}', '"', '\'', ',', ';', '!', '?', '$', '%'])
        .trim_end_matches('.')
        .trim_end_matches('%');
    let number = number.strip_prefix(['+', '-']).unwrap_or(number);
    let Some((whole, fraction)) = number.split_once('.') else {
        return false;
    };
    whole.bytes().all(|b| b.is_ascii_digit())
        && !fraction.is_empty()
        && fraction.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes_are_not_limited_to_web_links_or_colon_slash_forms() {
        for text in [
            "data:,picture",
            "DATA:,picture",
            "(data:,picture)",
            "custom+image:picture",
            "custom.image:picture",
            "urn:example:picture",
            "javascript:alert(1)",
            "blob:picture",
            "mailto:picture",
            "tel:1234",
        ] {
            assert!(!plain(text), "{text}");
        }
        for text in [
            "Progress: ready",
            "Review: nothing missing",
            "At 12:30",
            "Use .5 scale",
        ] {
            assert!(plain(text), "{text}");
        }
    }

    #[test]
    fn decimal_prose_does_not_allow_hosts_or_image_filenames() {
        for text in [
            "0.5", "1.5.", "(.5)", "(-2.5)", "+3.25", "$12.50", "10.25%.",
        ] {
            assert!(plain(text), "{text}");
        }
        for text in [
            "8.8.8.8",
            "127.0.0.1",
            "1.5.png",
            "(1.5.png)",
            "bad。test",
            "bad．test",
            "bad｡test",
        ] {
            assert!(!plain(text), "{text}");
        }
    }
}
