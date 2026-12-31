//! Whether a new factory's lead may read your code (spec §13.1), in words:
//! the same in the TUI and the CLI, and in the Mac app.

use super::{Act, Answer};
use crate::text::clean;
use forge_proto::{GrantScope, ReadCodeAsk};

/// What a yes comes to.
pub const READS_ONLY: &str = "It changes nothing by it. What it reads goes to Claude, as what any \
                              bot reads does.";

/// What is asked. Its folder stands under it.
pub fn read_code_title(ask: &ReadCodeAsk) -> String {
    format!("May {} read your code?", clean(&ask.bot))
}

pub(super) fn read_code_words(ask: &ReadCodeAsk) -> String {
    format!(
        "asks whether {} may read your code in {}",
        ask.bot, ask.folder
    )
}

/// Yes, for each project's code on this Mac, or not now. Either starts the
/// lead.
pub(super) fn read_code_answers(ask: &ReadCodeAsk) -> Vec<Answer> {
    let no = format!("not now · {} asks before it reads any", clean(&ask.bot));
    vec![
        Answer::new(
            &['y', '1'],
            Act::Answer(GrantScope::Once),
            "yes · the code of later projects too",
        ),
        Answer::new(&['n'], Act::Answer(GrantScope::Deny), no),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_answered_yes_or_not_now_and_kept_no_other_way() {
        let ask = ReadCodeAsk {
            bot: "lead".into(),
            folder: "~/git/shop".into(),
        };
        assert_eq!(read_code_title(&ask), "May lead read your code?");
        let answers = read_code_answers(&ask);
        let given: Vec<_> = answers
            .iter()
            .map(|a| (a.key(), &a.act, &*a.label))
            .collect();
        let yes = "yes · the code of later projects too";
        let no = "not now · lead asks before it reads any";
        assert_eq!(
            given,
            [
                ('y', &Act::Answer(GrantScope::Once), yes),
                ('n', &Act::Answer(GrantScope::Deny), no),
            ]
        );
    }
}
