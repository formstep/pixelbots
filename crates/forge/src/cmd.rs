//! The CLI's commands, grouped by what they act on.

pub mod admin;
pub mod approvals;
pub mod bots;
pub mod cards;
pub mod chat;
pub mod chrome_extension;
pub mod dogfood;
#[cfg(test)]
pub(crate) mod fake_forged;
pub mod folders;
pub mod git;
pub mod github;
pub mod mcp;
pub mod memory;
pub mod pause;
pub mod phone;
pub mod project_files;
pub mod projects;
pub mod routines;
pub mod runs;
pub mod templates;
pub mod workflows;

/// `--factory`, as the protocol's params expect it.
fn factory_params(factory: Option<String>) -> forge_proto::FactoryParams {
    forge_proto::FactoryParams { factory }
}

/// How far in what goes on from a line that begins with a name (`trust:`)
/// starts: the column after that name.
const SET_IN: usize = 11;

/// How wide the terminal is that prints what's said; none where that goes
/// to a file or a pipe.
fn terminal_columns() -> Option<usize> {
    use ratatui::crossterm::terminal::size;
    match forge::text::Out::stdout() {
        forge::text::Out::Terminal => Some(size().map_or(80, |(columns, _)| usize::from(columns))),
        forge::text::Out::File => None,
    }
}

/// Whether to go on with something that can't be undone: `--yes` says so;
/// else you're asked at a terminal, and without one it's refused.
fn confirmed(question: &str, yes: bool) -> anyhow::Result<bool> {
    use std::io::{BufRead, IsTerminal, Write};
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        anyhow::bail!("{question}: say `--yes` to do it without a terminal to ask at");
    }
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(yes_answer(&answer))
}

/// Whether a typed answer is yes.
fn yes_answer(answer: &str) -> bool {
    matches!(answer.trim(), "y" | "Y" | "yes" | "Yes")
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_yes_is_yes() {
        for yes in ["y", "Y\n", " yes "] {
            assert!(super::yes_answer(yes), "{yes:?}");
        }
        for no in ["", "\n", "n", "no", "yy", "sure"] {
            assert!(!super::yes_answer(no), "{no:?}");
        }
    }
}
