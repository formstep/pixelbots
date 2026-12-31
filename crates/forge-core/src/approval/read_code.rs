//! Whether the lead may read the code a new factory was made for (spec §8.4,
//! §13.1).
//!
//! Forge asks it once, as it makes the factory, and nothing runs or reads
//! before you answer. Your yes is kept as yours on this Mac, for the lead's
//! reading and for nothing else.

use crate::Slug;
use crate::git::GitAction;
use crate::permissions::{Grant, Mode};
use crate::run::FileOp;
use serde::{Deserialize, Serialize};

/// What's asked: may `bot`, the factory's lead, read the code in `folder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadCodeAsk {
    pub bot: Slug,
    /// The folder with your code, as you'd write it: `~/git/shop`.
    pub folder: String,
}

impl ReadCodeAsk {
    /// What's asked, as a notice begins: `May lead read your code in
    /// ~/git/shop?`.
    pub fn what(&self) -> String {
        format!("May {} read your code in {}?", self.bot, self.folder)
    }

    /// What a yes keeps on this Mac: reading files, and what's committed.
    /// Grants are kept by bot, so it holds in every folder of the factory's
    /// projects, as the ask says.
    pub fn grants() -> [Grant; 2] {
        [
            Grant::Files {
                op: FileOp::Read,
                mode: Mode::Always,
            },
            Grant::Git {
                action: GitAction::Read,
                mode: Mode::Always,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::parse;
    use crate::config::{BotToml, bot_rules};
    use crate::permissions::{Action, RuleSet, RuleSource, Verdict};
    use crate::starter;

    /// The rules of a new factory's lead: as it's shipped, and with your yes.
    fn rules(yes: bool) -> RuleSet {
        let (toml, _) = starter::bot("lead").expect("the starter's lead");
        let lead: BotToml = toml::from_str(toml).expect("reads");
        let mut rules = bot_rules(&lead.permissions).expect("rules");
        if yes {
            let kept = ReadCodeAsk::grants();
            let kept = RuleSet::from_grants(&kept, RuleSource::PersonalGrant);
            rules.extend(kept.expect("grants"));
        }
        rules
    }

    #[test]
    fn without_your_yes_a_new_factorys_lead_asks_before_it_reads_anything() {
        let rules = rules(false);
        assert_eq!(
            rules.decide(Action::File(FileOp::Read)).verdict,
            Verdict::Ask
        );
        for cmd in ["git log", "git show HEAD:src/main.rs", "ls", "cat x"] {
            let decided = rules.decide_command(&parse(cmd).expect("parses"));
            assert_eq!(decided.verdict, Verdict::Ask, "{cmd}");
        }
    }

    /// Your yes is to reading. Whatever else it may, asks about or never
    /// does stays as its `bot.toml` has it.
    #[test]
    fn a_yes_lets_the_lead_read_files_and_history_and_widens_nothing_else() {
        let (before, after) = (rules(false), rules(true));
        assert_eq!(
            after.decide(Action::File(FileOp::Read)).verdict,
            Verdict::Allow
        );
        let verdict =
            |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).expect("parses")).verdict;
        for cmd in [
            "git log --oneline",
            "git status",
            "git show HEAD:src/main.rs",
        ] {
            assert_eq!(verdict(&after, cmd), Verdict::Allow, "{cmd}");
        }
        for (cmd, stays) in [
            ("git commit -m x", Verdict::Deny),
            ("git push origin main", Verdict::Deny),
            ("git config a b", Verdict::Deny),
            ("git log --frobnicate", Verdict::Ask),
            ("cat src/main.rs", Verdict::Ask),
            ("rm -rf src", Verdict::Ask),
            ("git log && rm -rf src", Verdict::Ask),
            ("git log > notes.md", Verdict::Ask),
        ] {
            assert_eq!(verdict(&before, cmd), stays, "{cmd}, before");
            assert_eq!(verdict(&after, cmd), stays, "{cmd}, after");
        }
        for op in [FileOp::Write, FileOp::Delete] {
            let (was, is) = (
                before.decide(Action::File(op)),
                after.decide(Action::File(op)),
            );
            assert_eq!(is, was, "{op}");
            assert_ne!(is.verdict, Verdict::Allow, "{op}");
        }
        assert_eq!((after.projects, after.bots), (before.projects, before.bots));
        assert_eq!(after.board, before.board);
    }
}
