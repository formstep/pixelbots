//! Redaction of secrets from text a bot or a person will see (spec §16.2).
//!
//! Command output and tool results pass through a [`Redactor`] before they
//! reach the model, the chat or the log. It removes two kinds of secrets:
//! values Forge knows (Keychain entries, `.env` values), matched literally,
//! and tokens in well-known key formats (`xai-…`, `ghp_…`, `AKIA…`, private
//! key blocks), matched by shape. This module only transforms text; finding
//! the known values is the daemon's job.

use std::borrow::Cow;

/// What a removed secret is replaced with.
pub const MARK: &str = "[redacted]";

/// Known values shorter than this are not redacted: they would match too
/// much ordinary text to be useful (`true`, `3000`, `dev`).
pub const MIN_LITERAL: usize = 8;

/// A token format: a prefix, the characters its body may contain and the
/// shortest body that counts.
struct Shape {
    prefix: &'static str,
    body: fn(char) -> bool,
    min_body: usize,
}

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn token(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn upper_alnum(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

/// Key formats of the services Forge and its bots commonly touch.
const SHAPES: &[Shape] = &[
    Shape {
        prefix: "xai-",
        body: alnum,
        min_body: 20,
    },
    Shape {
        prefix: "sk-",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "ghp_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "gho_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghu_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghs_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghr_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "github_pat_",
        body: token,
        min_body: 40,
    },
    Shape {
        prefix: "glpat-",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "AKIA",
        body: upper_alnum,
        min_body: 16,
    },
    Shape {
        prefix: "ASIA",
        body: upper_alnum,
        min_body: 16,
    },
    Shape {
        prefix: "xoxb-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxp-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxa-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxr-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxs-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "sntrys_",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "AIza",
        body: token,
        min_body: 30,
    },
    Shape {
        prefix: "Bearer ",
        body: token_or_dot,
        min_body: 16,
    },
];

fn token_or_dot(c: char) -> bool {
    token(c) || c == '.' || c == '=' || c == '+' || c == '/'
}

const PEM_BEGIN: &str = "-----BEGIN ";
const PEM_END: &str = "-----END ";
const PEM_KEY: &str = "PRIVATE KEY-----";

/// Removes secrets from text. Build one per run from the values Forge knows.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    /// Longest first, so a value containing another is removed whole.
    literals: Vec<String>,
}

impl Redactor {
    pub fn new(literals: impl IntoIterator<Item = String>) -> Self {
        let mut literals: Vec<String> = literals
            .into_iter()
            .map(|l| l.trim().to_string())
            .filter(|l| l.chars().count() >= MIN_LITERAL)
            .collect();
        literals.sort_by_key(|l| std::cmp::Reverse(l.len()));
        literals.dedup();
        Self { literals }
    }

    /// Whether `text` holds a known value or a key-shaped token: what
    /// [`Self::redact`] would remove.
    pub fn holds_secret(&self, text: &str) -> bool {
        matches!(self.redact(text), Cow::Owned(_))
    }

    /// The text with every known value and key-shaped token replaced by
    /// [`MARK`]. Borrows when nothing was found.
    pub fn redact<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let mut out = Cow::Borrowed(text);
        for literal in &self.literals {
            if out.contains(literal.as_str()) {
                out = Cow::Owned(out.replace(literal.as_str(), MARK));
            }
        }
        if let Some(pem) = redact_pem(&out) {
            out = Cow::Owned(pem);
        }
        if let Some(shaped) = redact_shapes(&out) {
            out = Cow::Owned(shaped);
        }
        out
    }
}

/// Private key blocks, from their BEGIN line to their END line.
fn redact_pem(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    let mut found = false;
    while let Some(start) = rest.find(PEM_BEGIN) {
        let after_begin = &rest[start..];
        let line_end = after_begin.find('\n').unwrap_or(after_begin.len());
        if !after_begin[..line_end].contains(PEM_KEY) {
            out.push_str(&rest[..start + PEM_BEGIN.len()]);
            rest = &rest[start + PEM_BEGIN.len()..];
            continue;
        }
        found = true;
        out.push_str(&rest[..start]);
        // Up to the end of the END line, or everything if it never ends.
        let block_len = after_begin.find(PEM_END).map_or(after_begin.len(), |end| {
            let tail = &after_begin[end..];
            end + tail.find(PEM_KEY).map_or(tail.len(), |k| k + PEM_KEY.len())
        });
        // One mark per line, so line numbers after it stay true.
        let lines = after_begin[..block_len].split('\n').count();
        out.push_str(&vec![MARK; lines].join("\n"));
        rest = &after_begin[block_len..];
    }
    found.then(|| {
        out.push_str(rest);
        out
    })
}

/// Tokens in a known format. A token starts at a word boundary.
fn redact_shapes(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut found = false;
    let mut copied = 0;
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < text.len() {
        let boundary = i == 0 || !token(char::from(bytes[i - 1]));
        if boundary && text.is_char_boundary(i) {
            let at = &text[i..];
            if let Some(len) = SHAPES.iter().find_map(|s| shaped_len(s, at)) {
                found = true;
                out.push_str(&text[copied..i]);
                out.push_str(MARK);
                i += len;
                copied = i;
                continue;
            }
        }
        i += 1;
    }
    found.then(|| {
        out.push_str(&text[copied..]);
        out
    })
}

/// The length of the token of shape `s` at the start of `at`, if one is there.
fn shaped_len(s: &Shape, at: &str) -> Option<usize> {
    let body = at.strip_prefix(s.prefix)?;
    let body_len: usize = body
        .chars()
        .take_while(|c| (s.body)(*c))
        .map(char::len_utf8)
        .sum();
    (body.get(..body_len)?.chars().count() >= s.min_body).then_some(s.prefix.len() + body_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Redactor {
        Redactor::default()
    }

    #[test]
    fn known_values_are_removed_wherever_they_appear() {
        let r = Redactor::new(["s3cr3t-value-123".to_string(), "short".to_string()]);
        assert_eq!(
            r.redact("token=s3cr3t-value-123; again s3cr3t-value-123"),
            "token=[redacted]; again [redacted]"
        );
        assert_eq!(
            r.redact("short stays"),
            "short stays",
            "too short to redact"
        );
    }

    #[test]
    fn a_longer_value_containing_a_shorter_one_goes_whole() {
        let r = Redactor::new(["abcdefgh".to_string(), "abcdefgh-ijklmnop".to_string()]);
        assert_eq!(r.redact("x abcdefgh-ijklmnop y"), "x [redacted] y");
    }

    #[test]
    fn key_shaped_tokens_are_removed() {
        let cases = [
            "xai-AbCdEfGhIjKlMnOpQrStUvWx",
            "sk-proj-abcdefghijklmnopqrstuv",
            "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            "github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz",
            "AKIAIOSFODNN7EXAMPLE",
            "xoxb-1234567890-abcdefghij",
            "glpat-abcdefghijklmnopqrst",
        ];
        for key in cases {
            let line = format!("export KEY={key} # set");
            assert_eq!(none().redact(&line), "export KEY=[redacted] # set", "{key}");
        }
        assert_eq!(
            none().redact("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig"),
            "Authorization: [redacted]"
        );
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for text in [
            "sk-learn is a library",
            "task-xai-thing",
            "ghp_short",
            "the AKIA prefix alone",
            "Bearer of bad news",
            "naïve café — ünïcode ok",
        ] {
            assert_eq!(none().redact(text), text);
            assert!(matches!(none().redact(text), Cow::Borrowed(_)));
        }
    }

    #[test]
    fn private_keys_are_removed_whole() {
        let text = "before\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\nAAAA\n-----END OPENSSH PRIVATE KEY-----\nafter";
        assert_eq!(
            none().redact(text),
            "before\n[redacted]\n[redacted]\n[redacted]\n[redacted]\nafter",
            "one mark per line, so line numbers stay true"
        );
        let cut = "-----BEGIN RSA PRIVATE KEY-----\nMIIEow";
        assert_eq!(
            none().redact(cut),
            "[redacted]\n[redacted]",
            "an unterminated key goes to the end"
        );
        let cert = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";
        assert_eq!(none().redact(cert), cert, "certificates are public");
    }
}
