//! Structured identities and factory files each ask is about. Project paths,
//! arbitrary text and tool arguments never stand for factory identities.

use super::{Ask, AskTarget};
use crate::board::Who;
use std::borrow::Cow;

/// Names an ask depends on, for deletion and rename admission checks.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct References<'a> {
    pub bots: Vec<&'a str>,
    pub factory_files: Vec<Cow<'a, str>>,
}

impl Ask {
    /// Explicit bot identities and factory-scoped files, not words that happen
    /// to look like them. Every new kind must decide what it references here.
    pub fn references(&self) -> References<'_> {
        let mut refs = References::default();
        match self {
            Self::Permission(ask) => match &ask.target {
                AskTarget::Card { ready, .. } => {
                    if let Some(ready) = ready {
                        refs.bots.push(&ready.assignee);
                    }
                }
                AskTarget::Move(ask) => {
                    refs.who(ask.card.assignee.as_ref());
                    refs.bots.extend(ask.starts.iter().map(|s| s.bot.as_str()));
                }
                AskTarget::Edit(ask) => {
                    if let Some(assignee) = &ask.assignee {
                        refs.who(assignee.was.as_ref());
                        refs.who(assignee.now.as_ref());
                    }
                }
                // These paths are in a project's workspace, never the factory.
                // Commands and MCP arguments are not structured bot references.
                AskTarget::File { .. }
                | AskTarget::Command { .. }
                | AskTarget::Comment { .. }
                | AskTarget::Tool { .. } => {}
            },
            Self::Trust(ask) => refs.factory_files.push(Cow::Borrowed(&ask.path)),
            Self::Proposal(ask) => {
                refs.bots.push(&ask.bot);
                refs.factory_files.push(Cow::Borrowed(&ask.file));
            }
            Self::Mention(ask) => refs.bots.push(&ask.bot),
            Self::RunStart(ask) => refs.bots.extend([ask.bot.as_str(), ask.by.as_str()]),
            Self::SkillChange(ask) => {
                refs.bots.push(&ask.bot);
                refs.factory_files.push(Cow::Owned(ask.file()));
            }
            Self::Brief(ask) => {
                refs.bots.push(&ask.bot);
                refs.factory_files.push(Cow::Owned(ask.file()));
            }
            Self::Term(ask) => {
                refs.bots.push(&ask.bot);
                refs.factory_files.push(Cow::Owned(ask.file()));
            }
            Self::Decision(ask) => {
                refs.bots.push(&ask.bot);
                refs.factory_files.push(Cow::Owned(ask.file()));
            }
            Self::Done(ask) => {
                if let Some(said) = &ask.said {
                    refs.bots.push(&said.bot);
                }
                refs.bots
                    .extend(ask.after.starts.iter().map(|s| s.bot.as_str()));
                refs.bots
                    .extend(ask.after.works_on.as_ref().map(crate::Slug::as_str));
                // `edited` contains project paths, not factory paths.
            }
            Self::Plan(ask) => {
                refs.bots.push(&ask.by);
                refs.bots.extend(ask.bots.iter().map(crate::Slug::as_str));
                refs.bots.extend(ask.new_bots.iter().map(|b| b.id.as_str()));
                refs.bots.extend(ask.cards.iter().map(|c| c.bot.as_str()));
            }
            Self::ProjectChange(ask) => {
                refs.bots.push(&ask.by);
                if let Some(bots) = &ask.bots {
                    refs.bots
                        .extend(bots.was.iter().chain(&bots.now).map(crate::Slug::as_str));
                }
            }
            Self::NewBot(ask) => refs.bots.extend([ask.by.as_str(), ask.bot.id.as_str()]),
            Self::BotChange(ask) => {
                refs.bots.extend([ask.by.as_str(), ask.bot.as_str()]);
                refs.factory_files.push(Cow::Borrowed(&ask.file));
            }
            Self::ReadCode(ask) => refs.bots.push(ask.bot.as_str()),
            Self::Budget(_) | Self::McpTools(_) | Self::Gate(_) | Self::Question(_) => {}
        }
        refs
    }
}

#[cfg(test)]
mod tests;

impl<'a> References<'a> {
    fn who(&mut self, who: Option<&'a Who>) {
        match who {
            Some(Who::Bot(bot)) => self.bots.push(bot.as_str()),
            Some(Who::You | Who::Forge) | None => {}
        }
    }

    /// Whether it names this identity or a file beneath its factory folder.
    pub fn about(&self, bot: &str, folder: &str) -> bool {
        self.bots.contains(&bot)
            || self.factory_files.iter().any(|path| {
                path.strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
    }
}
