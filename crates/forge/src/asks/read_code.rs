//! Whether a new factory's lead may read your code (spec §13.1), in words:
//! the same as in the Mac app.

use super::{Act, Answer};
use crate::text::clean;
use forge_proto::{GrantScope, ReadCodeAsk};

/// What a yes comes to.
pub const READS_ONLY: &str = "It changes nothing by it. What it reads goes to Claude, as what any \
                              bot reads does.";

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
            Act::Answer(GrantScope::Once),
            "yes · the code of later projects too",
        ),
        Answer::new(Act::Answer(GrantScope::Deny), no),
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
        let answers = read_code_answers(&ask);
        let given: Vec<_> = answers.iter().map(|a| (a.act, &*a.label)).collect();
        let yes = "yes · the code of later projects too";
        let no = "not now · lead asks before it reads any";
        assert_eq!(
            given,
            [
                (Act::Answer(GrantScope::Once), yes),
                (Act::Answer(GrantScope::Deny), no),
            ]
        );
    }
}
