//! What in a factory's own files names a bot, so that they wouldn't load
//! without it.

use super::Factory;
use crate::ids::Slug;
use crate::routine::{Action, Routine, Trigger};
use crate::workflow::{Does, Workflow};

/// What needs a bot: the lead's role, or each file that names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeededBy {
    /// It leads the factory.
    Lead,
    /// This routine starts it, waits for its runs or skips its work.
    Routine(Slug),
    /// A step of this workflow is its.
    Workflow(Slug),
    /// This policy holds for the bots it names, and it's one of them.
    Policy(String),
}

impl Factory {
    /// The lead's role must pass to another bot first. For any other bot,
    /// every file that still needs it, grouped by kind and ordered by name.
    pub fn needs(&self, bot: &Slug) -> Vec<NeededBy> {
        if self.team().lead == bot {
            return vec![NeededBy::Lead];
        }
        let routines = self
            .routines
            .values()
            .filter(|r| r.names(bot))
            .map(|r| NeededBy::Routine(r.name.clone()));
        let workflows = self
            .workflows
            .values()
            .filter(|w| w.names(bot))
            .map(|w| NeededBy::Workflow(w.id.clone()));
        let policies = self
            .policies
            .iter()
            .filter(|(_, p)| p.bots.contains(bot))
            .map(|(name, _)| NeededBy::Policy(name.clone()));
        routines.chain(workflows).chain(policies).collect()
    }
}

impl Routine {
    fn names(&self, bot: &Slug) -> bool {
        let waits_for = match &self.trigger {
            Trigger::RunFinished { bot, .. } => bot.as_ref(),
            _ => None,
        };
        self.action == Action::Bot(bot.clone())
            || waits_for == Some(bot)
            || self.guards.skip_if_author.contains(bot)
    }
}

impl Workflow {
    fn names(&self, bot: &Slug) -> bool {
        let mut steps = self.steps.iter();
        steps.any(|step| matches!(&step.does, Does::Bot { bot: of, .. } if of == bot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load_factory;

    const FILES: [(&str, &str); 6] = [
        (
            "routines/review.toml",
            "[routine]\nname = \"review\"\n[trigger]\non = \"commit\"\n\
             [action]\nbot = \"starts\"\ninstruction = \"Look.\"\n\
             [guards]\nskip_if_author = [\"skipped\"]\n",
        ),
        (
            "routines/after.toml",
            "[routine]\nname = \"after\"\n[trigger]\non = \"run_finished\"\nbot = \"waited-for\"\n\
             [action]\nbot = \"lead\"\ninstruction = \"Look.\"\n",
        ),
        (
            "workflows/fix.toml",
            "[workflow]\nid = \"fix\"\nversion = 1\n\
             [[step]]\nkey = \"do\"\nkind = \"bot\"\nbot = \"steps\"\ninstruction = \"Fix it.\"\n",
        ),
        ("policies/caps.toml", "bots = [\"capped\"]\n"),
        // One for every bot names none.
        ("policies/all.toml", "description = \"All\"\n"),
        ("bots/free/notes.md", "It's told of lead.\n"),
    ];

    #[test]
    fn every_reference_is_collected_once_in_group_and_name_order() {
        let dir = forge_testkit::temp_factory();
        for (path, text) in &FILES[..5] {
            let text = text
                .replace("starts", "developer")
                .replace("skipped", "developer")
                .replace("waited-for", "developer")
                .replace("steps", "developer")
                .replace("capped", "developer");
            forge_testkit::write(dir.path(), path, &text);
        }
        let factory = load_factory(dir.path()).expect("it loads");
        let slug = |id| Slug::new(id).expect(id);
        assert_eq!(
            factory.needs(&slug("developer")),
            vec![
                NeededBy::Routine(slug("after")),
                NeededBy::Routine(slug("review")),
                NeededBy::Workflow(slug("fix")),
                NeededBy::Policy("caps".into()),
            ]
        );
    }

    #[test]
    fn whatever_the_factory_wouldnt_load_without_needs_a_bot() {
        let dir = forge_testkit::temp_factory();
        for (path, text) in FILES {
            forge_testkit::write(dir.path(), path, text);
        }
        for id in ["starts", "skipped", "waited-for", "steps", "capped", "free"] {
            let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
            forge_testkit::write(dir.path(), &format!("bots/{id}/bot.toml"), &toml);
            forge_testkit::write(dir.path(), &format!("bots/{id}/system.md"), "Work.");
        }
        let factory = load_factory(dir.path()).expect("it loads");
        let slug = |id| Slug::new(id).expect(id);
        for (bot, by) in [
            ("lead", Some(NeededBy::Lead)),
            ("starts", Some(NeededBy::Routine(slug("review")))),
            ("skipped", Some(NeededBy::Routine(slug("review")))),
            ("waited-for", Some(NeededBy::Routine(slug("after")))),
            ("steps", Some(NeededBy::Workflow(slug("fix")))),
            ("capped", Some(NeededBy::Policy("caps".into()))),
            ("free", None),
        ] {
            assert_eq!(
                factory.needs(&slug(bot)),
                by.clone().into_iter().collect::<Vec<_>>(),
                "{bot}"
            );
            let folder = dir.path().join("bots").join(bot);
            let aside = dir.path().join("aside");
            std::fs::rename(&folder, &aside).expect("put aside");
            let loads = load_factory(dir.path()).is_ok();
            assert_eq!(loads, by.is_none(), "{bot}: the loader says the same");
            std::fs::rename(&aside, &folder).expect("put back");
        }
    }
}
