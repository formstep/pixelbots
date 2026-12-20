//! The user guide's examples (`docs/guide/*.md`), for the tests that keep
//! them true: its factory files load and its `forge` commands parse.
//!
//! This reads the fenced blocks and nothing else; what a block must be is
//! each test's to say.

use std::path::{Path, PathBuf};

/// One fenced block of a page: ```` ```toml ```` up to its closing fence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The page's file name, `bots.md`.
    pub page: String,
    /// The line of the opening fence, from 1.
    pub line: usize,
    /// What follows the opening fence: `toml`, or `markdown skills/x/SKILL.md`.
    pub info: String,
    /// The lines between the fences, each ending in a newline.
    pub text: String,
}

impl Block {
    /// The block's language: the info string's first word.
    pub fn lang(&self) -> &str {
        self.info.split_whitespace().next().unwrap_or_default()
    }

    /// The info string's second word, which names the file a markdown
    /// example is: `markdown skills/x/SKILL.md`.
    pub fn file(&self) -> Option<&str> {
        self.info.split_whitespace().nth(1)
    }

    /// Where it is, for a failure: `docs/guide/bots.md:40`.
    pub fn at(&self) -> String {
        format!("docs/guide/{}:{}", self.page, self.line)
    }
}

/// The guide's folder in this repository.
pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
}

/// Every fenced block of every page, the pages by name.
pub fn blocks() -> Vec<Block> {
    let mut pages: Vec<PathBuf> = std::fs::read_dir(dir())
        .expect("docs/guide is there")
        .map(|entry| entry.expect("a page").path())
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
    pages
        .iter()
        .flat_map(|path| {
            let page = path
                .file_name()
                .expect("a file")
                .to_string_lossy()
                .into_owned();
            let text = std::fs::read_to_string(path).expect("a page reads");
            fenced(&page, &text)
        })
        .collect()
}

/// The fenced blocks of one page's `text`.
pub fn fenced(page: &str, text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut open: Option<Block> = None;
    for (n, line) in text.lines().enumerate() {
        let fence = line.trim_start().strip_prefix("```");
        match (&mut open, fence) {
            (None, Some(info)) => {
                open = Some(Block {
                    page: page.into(),
                    line: n + 1,
                    info: info.trim().into(),
                    text: String::new(),
                });
            }
            (Some(_), Some(_)) => blocks.extend(open.take()),
            (Some(block), None) => {
                block.text.push_str(line);
                block.text.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "{page}: a block is never closed");
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_s_blocks_are_read_with_their_language_file_and_line() {
        let page = "Intro.\n\n```toml\n# forge.toml\n[factory]\n```\n\n\
                    ```markdown skills/x/SKILL.md\n---\nname: x\n```\n";
        let found = fenced("bots.md", page);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].lang(), found[0].file(), found[0].line),
            ("toml", None, 3)
        );
        assert_eq!(found[0].text, "# forge.toml\n[factory]\n");
        assert_eq!(found[0].at(), "docs/guide/bots.md:3");
        assert_eq!(
            (found[1].lang(), found[1].file()),
            ("markdown", Some("skills/x/SKILL.md"))
        );
    }
}
