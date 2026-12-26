//! The prompt under a page (`page_prompt`) at each step of asking a bot
//! from it, and hidden there and in the chat, for a person to look at (`pages`) and for the guards that read
//! every screen.

use super::*;
use crate::tui::composer::Posted;
use crate::tui::keys::tests::type_text;

/// `page` with `text` typed in the prompt under it.
fn typed(page: App, text: &str) -> App {
    let mut app = page;
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, text);
    app
}

/// `page` with a message sent from it, and what came of that.
fn sent(page: App, answer: Result<Posted, String>) -> App {
    sent_as(page, "move it to review once the tests pass", answer)
}

/// `page` with `text` sent from it, and what came of that.
pub(super) fn sent_as(page: App, text: &str, answer: Result<Posted, String>) -> App {
    let mut app = typed(page, text);
    let message = app.outgoing().expect("the lead to send it to");
    app.post(message.clone());
    app.update(Msg::Posted { message, answer });
    app
}

/// `board`, `knowledge` and `runs` with what you write under them. A message
/// that waits for you to confirm it isn't among them: leaving its page
/// makes it a draft again, and a click may leave.
pub(super) fn prompts(
    board: impl Fn() -> App,
    knowledge: App,
    runs: App,
) -> Vec<(&'static str, App)> {
    let started = Posted {
        bots: vec!["lead".into()],
        ..Posted::default()
    };
    let long = "file this decision under checkout, and have qa say in it which of the tests \
                still wait for the timer and why nobody saw it before the release";
    vec![
        ("board-prompt", typed(board(), "move it to review")),
        ("board-prompt-names", typed(board(), "@")),
        ("board-sent", sent(board(), Ok(started))),
        ("knowledge-prompt", typed(knowledge, long)),
        (
            "runs-prompt-refused",
            sent(runs, Err("the message is too long".into())),
        ),
    ]
}

/// `board` and `chat` with the prompt hidden, moving around.
pub(super) fn hidden(board: App, chat: App) -> Vec<(&'static str, App)> {
    let hide = |mut app: App| {
        press(&mut app, KeyCode::BackTab);
        assert!(!app.prompt_shown());
        app
    };
    vec![
        ("board-prompt-hidden", hide(board)),
        ("chat-prompt-hidden", hide(chat)),
    ]
}
