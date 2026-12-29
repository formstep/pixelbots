//! Joined Markdown files at the requested sizes, using the repository's
//! original documents as well as focused examples. Source text stays intact.

use super::sidebar::print;
use super::*;
use crate::tui::markup::{self, Block, Reply, Voice};
use crate::tui::project_files::tests::{four, listed, open, sends};
use crate::tui::view::words::Words;

const DOCS: &[(&str, &str)] = &[
    ("AGENTS.md", include_str!("../../../../../../AGENTS.md")),
    ("DESIGN.md", include_str!("../../../../../../DESIGN.md")),
    ("spec.md", include_str!("../../../../../../docs/spec.md")),
];

fn file(name: &str, source: &str) -> App {
    let mut app = super::project::said();
    open(&mut app);
    let mut file = four().remove(0);
    file.name = name.into();
    listed(&mut app, vec![file]);
    sends(&mut app, source);
    app
}

#[test]
fn markdown_files_as_drawn() {
    let cases = [
        (
            "inline-headings.md",
            "## [Guide](guide.md)\nBody\ncontinued\n\n## `Code title`\nAnother body\ncontinued",
        ),
        (
            "paragraph.md",
            "A paragraph broken\nby hand, with **bold words**.\n\n- A list item\n  with a continuation\n- Another item",
        ),
        (
            "breaks.md",
            "A hard break  \nstays here.\n\n> A quote's first line\n> stays a line.\n\n```sh\ncargo test\n```\n\nA | B\n---|---\n1 | 2",
        ),
        (
            "literal-marks.md",
            "**Bold over\ntwo lines** stays literal.\n\nA command\\\nis not joined.\n\n    intentional\n    indentation",
        ),
    ];
    for (name, source) in cases.into_iter().chain(DOCS.iter().copied()) {
        for size in [(60, 20), (80, 24), (120, 40), (164, 40)] {
            for at in [KeyCode::Home, KeyCode::PageDown, KeyCode::End] {
                let mut app = file(name, source);
                app.update(Msg::Resized {
                    width: size.0,
                    height: size.1,
                });
                press(&mut app, at);
                let title = format!("{name}, {at:?}");
                let drawn = print(&title, &mut app, size);
                if name == "paragraph.md" && at == KeyCode::Home {
                    for rows in drawn {
                        assert!(
                            rows.iter()
                                .any(|row| row.contains("A paragraph broken by hand"))
                        );
                    }
                }
                assert_eq!(app.file_text().unwrap().as_ref().unwrap().text, source);
            }
        }
    }
}

#[test]
fn design_front_matter_keeps_source_breaks_and_indentation() {
    let source = include_str!("../../../../../../DESIGN.md");
    let front = source.split_once("\n\n").unwrap().0;
    assert!(front.starts_with("---\n") && front.ends_with("\n---"));
    let expected = markup::read(front, Reply::Whole);
    let blocks = markup::joined(source);
    assert_eq!(blocks.get(..expected.len()), Some(expected.as_slice()));
}

/// A changed break must not change which words were recognized, their
/// styles, or any block that wasn't a paragraph, even in our longest docs.
#[test]
fn original_documents_keep_every_word_style_and_literal_block() {
    for (name, source) in DOCS {
        let before = markup::read(source, Reply::Whole);
        let after = markup::joined(source);
        let words = |blocks: &[Block]| {
            blocks
                .iter()
                .filter_map(|block| match block {
                    Block::Line(line) => Some(line),
                    _ => None,
                })
                .flat_map(|line| &line.pieces)
                .filter(|p| p.look.voice != Voice::Blank)
                .filter_map(|p| {
                    let text: String = source[p.at.clone()]
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect();
                    (!text.is_empty()).then_some((text, p.look))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(words(&after), words(&before), "{name}");
        let literal = |blocks: Vec<Block>| {
            blocks
                .into_iter()
                .filter(|b| !matches!(b, Block::Line(_)))
                .collect::<Vec<_>>()
        };
        assert_eq!(literal(after), literal(before), "{name}");
        let t = Theme::color();
        let words = Words {
            text: source,
            links: Vec::new(),
            you: Vec::new(),
            t: &t,
            width: 100,
        };
        assert!(
            words.file().len() < words.page().len(),
            "{name}: source wraps are joined"
        );
    }
}
