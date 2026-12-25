//! `read_file`: a file's text without its secrets, its ends if it's long,
//! or an image shown to the model.

use super::{FileChange, ReadArgs, key, read_all, refused};
use crate::tools::Outcome;
use crate::workspace::Workspace;
use forge_core::digest::sha256_hex;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use serde_json::{Value, json};

/// The most of a file shown at once: its first and last 16 KB (spec §7.4).
const SHOWN_HEAD: usize = 16 * 1024;
const SHOWN_TAIL: usize = 16 * 1024;
/// The largest image shown to the model, in bytes: its base64 stays under
/// the 5 MB an image may be.
pub(crate) const MAX_IMAGE: usize = 3_750_000;

/// What the model is told about `read_file`.
pub fn spec() -> (&'static str, Value) {
    (
        "Read a text file in the project. Long files are shortened in the middle; \
         read a part with `offset` (first line, from 1) and `limit` (number of lines).",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path relative to the project folder" },
                "offset": { "type": "integer", "minimum": 1 },
                "limit": { "type": "integer", "minimum": 1 }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    )
}

/// Read a file. Secrets are removed from the whole text before the part
/// asked for is cut from it, so a key split across lines can't slip out
/// (spec §16.2).
pub fn run(ws: &Workspace, args: &ReadArgs, secrets: &Redactor) -> Outcome {
    let (file, real) = match ws.open_read(&args.path) {
        Ok(opened) => opened,
        Err(e) => return refused(&e),
    };
    let shown = ws.relative(&real);
    let bytes = match read_all(&file, &shown) {
        Ok(bytes) => bytes,
        Err(why) => return Outcome::refused(why),
    };
    let change = FileChange {
        path: key(&real),
        op: FileOp::Read,
        before: None,
        after: Some(sha256_hex(&bytes)),
        shown: shown.clone(),
        lines: None,
    };
    if let Some(kind) = image_kind(&bytes) {
        return image(&shown, &bytes, kind, change);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        let why = format!(
            "`{shown}` isn't text ({} bytes); it can't be shown.",
            bytes.len()
        );
        return Outcome::done(why, Some(change));
    };
    Outcome::done(excerpt(&secrets.redact(text), args), Some(change))
}

/// A PNG or a JPEG, told by its first bytes, never by its name.
pub(crate) fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

/// An image the model sees with the result. The text, which is what's
/// journaled, says what it is; the pixels are never kept, and Forge can't
/// look in them for secrets.
fn image(shown: &str, bytes: &[u8], mime_type: &str, change: FileChange) -> Outcome {
    use base64::Engine as _;
    if bytes.len() > MAX_IMAGE {
        let why = format!(
            "`{shown}` is an image of {} bytes; images over {MAX_IMAGE} bytes aren't shown.",
            bytes.len()
        );
        return Outcome::done(why, Some(change));
    }
    // A PNG's size is in its header.
    let size = if mime_type == "image/png" && bytes.len() >= 24 {
        let edge = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        format!("{}x{}, ", edge(16), edge(20))
    } else {
        String::new()
    };
    let hash = change.after.clone().unwrap_or_default();
    let text = format!(
        "`{shown}` is an image ({mime_type}, {size}{} bytes, sha256 {}); it's shown with this \
         result.",
        bytes.len(),
        hash.get(..12).unwrap_or(&hash)
    );
    let mut outcome = Outcome::done(text, Some(change));
    outcome.image = Some(forge_proto::ToolImage {
        mime_type: mime_type.into(),
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    });
    outcome
}

/// The lines asked for, shortened in the middle if they're long.
fn excerpt(text: &str, args: &ReadArgs) -> String {
    if args.offset.is_none() && args.limit.is_none() {
        return shorten(text);
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first = args.offset.unwrap_or(1).max(1);
    if first > lines.len() {
        return format!("[the file has {} lines]", lines.len());
    }
    let last = args.limit.map_or(lines.len(), |n| {
        first.saturating_add(n.max(1) - 1).min(lines.len())
    });
    let part: String = lines[first - 1..last].concat();
    format!(
        "[lines {first}–{last} of {}]\n{}",
        lines.len(),
        shorten(&part)
    )
}

/// The first and last 16 KB of a long text, cut at line ends where possible.
pub(crate) fn shorten(text: &str) -> String {
    if text.len() <= SHOWN_HEAD + SHOWN_TAIL {
        return text.to_string();
    }
    let mut head_end = floor_boundary(text, SHOWN_HEAD);
    if let Some(nl) = text[..head_end].rfind('\n') {
        head_end = nl + 1;
    }
    let mut tail_start = ceil_boundary(text, text.len() - SHOWN_TAIL);
    if let Some(nl) = text[tail_start..].find('\n') {
        tail_start += nl + 1;
    }
    let hidden = text[head_end..tail_start].matches('\n').count();
    format!(
        "{}[… {hidden} lines not shown; read them with offset and limit …]\n{}",
        &text[..head_end],
        &text[tail_start..]
    )
}

/// The largest char boundary at or before `i`.
fn floor_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The smallest char boundary at or after `i`.
fn ceil_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::files::tests::fixture;
    use std::fmt::Write as _;

    #[test]
    fn a_key_read_in_part_is_still_removed() {
        let mut f = fixture();
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n\
                   QyNTUxOQAAACD0000000000\n-----END OPENSSH PRIVATE KEY-----\nafter\n";
        std::fs::write(f.root.join("id_ed25519"), key).unwrap();
        let part = run(
            &f.ws,
            &ReadArgs {
                path: "id_ed25519".into(),
                offset: Some(2),
                limit: Some(2),
            },
            &Redactor::default(),
        );
        assert_eq!(part.text, "[lines 2–3 of 5]\n[redacted]\n[redacted]\n");
        let whole = f.read("id_ed25519");
        assert!(
            whole.text.ends_with("[redacted]\nafter\n"),
            "{}",
            whole.text
        );
    }

    #[test]
    fn binary_files_are_described_not_shown() {
        let mut f = fixture();
        std::fs::write(f.root.join("logo.png"), [0x89, b'P', 0xff, 0xfe]).unwrap();
        let out = f.read("logo.png");
        assert!(out.ok);
        assert_eq!(
            out.text,
            "`logo.png` isn't text (4 bytes); it can't be shown."
        );
        assert!(out.change.is_some(), "a read binary file may be replaced");
        assert!(out.image.is_none(), "a name isn't what makes an image");
    }

    /// A PNG or a JPEG goes to the model as an image; what's kept, the
    /// text, only says what it was.
    #[test]
    fn an_image_is_shown_to_the_model_and_described_in_the_text() {
        use base64::Engine as _;
        let mut f = fixture();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 1, 0x77, 0, 0, 0, 0xC8, 8, 6, 0, 0, 0]);
        std::fs::write(f.root.join("shot.png"), &png).unwrap();
        let out = f.read("shot.png");
        assert!(out.ok);
        assert!(
            out.text
                .starts_with("`shot.png` is an image (image/png, 375x200, 29 bytes, sha256 "),
            "{}",
            out.text
        );
        let image = out.image.unwrap();
        assert_eq!(image.mime_type, "image/png");
        let sent = base64::engine::general_purpose::STANDARD
            .decode(image.data)
            .unwrap();
        assert_eq!(sent, png);

        std::fs::write(f.root.join("photo"), [0xFF, 0xD8, 0xFF, 0xE0, 1, 2]).unwrap();
        assert_eq!(f.read("photo").image.unwrap().mime_type, "image/jpeg");

        let mut big = png.clone();
        big.resize(MAX_IMAGE + 1, 0);
        std::fs::write(f.root.join("big.png"), &big).unwrap();
        let out = f.read("big.png");
        assert!(out.image.is_none());
        assert!(
            out.text.contains("images over 3750000 bytes aren't shown"),
            "{}",
            out.text
        );
    }

    #[test]
    fn long_files_show_their_ends_and_parts_on_request() {
        let mut f = fixture();
        let text = (1..=5000).fold(String::new(), |mut text, n| {
            let _ = writeln!(text, "line {n}");
            text
        });
        std::fs::write(f.root.join("big.txt"), &text).unwrap();
        let out = f.read("big.txt");
        assert!(out.text.starts_with("line 1\nline 2\n"));
        assert!(out.text.ends_with("line 5000\n"));
        assert!(
            out.text
                .contains("lines not shown; read them with offset and limit")
        );
        assert!(out.text.len() < 33 * 1024);
        assert_eq!(out.change.unwrap().after, Some(sha256_hex(text.as_bytes())));

        let part = run(
            &f.ws,
            &ReadArgs {
                path: "big.txt".into(),
                offset: Some(10),
                limit: Some(2),
            },
            &Redactor::default(),
        );
        assert_eq!(part.text, "[lines 10–11 of 5000]\nline 10\nline 11\n");
        let beyond = run(
            &f.ws,
            &ReadArgs {
                path: "big.txt".into(),
                offset: Some(9000),
                limit: None,
            },
            &Redactor::default(),
        );
        assert_eq!(beyond.text, "[the file has 5000 lines]");
        // A limit past the last line is the last line, however large.
        let rest = run(
            &f.ws,
            &ReadArgs {
                path: "big.txt".into(),
                offset: Some(4999),
                limit: Some(usize::MAX),
            },
            &Redactor::default(),
        );
        assert_eq!(
            rest.text,
            "[lines 4999–5000 of 5000]\nline 4999\nline 5000\n"
        );
    }

    #[test]
    fn shortening_respects_characters() {
        let text = "é".repeat(20_000);
        let short = shorten(&text);
        assert!(short.starts_with('é') && short.ends_with('é'));
        assert!(short.contains("not shown"));
    }
}
