//! A new factory's first conversation (spec §13.1): Forge asks whether the
//! lead may read your code, and your answer starts the lead.
//!
//! The ask is made in the write that gives the factory its first project, so
//! it's there from the first moment or never, and once. It's made only if
//! there's something to read: without a folder, or with an empty one, your
//! first message starts the lead as any message does. Nothing runs and no
//! file is opened before you answer; the names at the top of the folder are
//! looked at, to see whether it's empty.
//!
//! Your answer, Forge's note of it and the lead's first run are one write
//! too. The run asks what you want help with. No message of yours started
//! it, so it can't propose a project or a bot: your reply starts the run that
//! can. A yes is then kept in `local.toml`, which no transaction covers:
//! [`keep_yes`] sees to one that forged was killed before it kept.

use crate::context::Work;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_approval_notice};
use crate::local::Folder;
use crate::plans::from_home;
use crate::redaction;
use crate::runs::budgets_for;
use crate::runs::opening::{Basis, Opening};
use crate::workplaces::{Workplace, Workplaces};
use forge_core::Slug;
use forge_core::approval::{ApprovalStatus, Ask, Notice, ReadCodeAsk, YesNo};
use forge_core::authz::Authorization;
use forge_core::chat::LEAD_CHAT;
use forge_core::config::LEAD;
use forge_core::conversation::ChatMessage;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus};
use forge_store::approvals::{self, NewApproval};
use forge_store::runs::{self, NewRun, Run, StartedBy};
use forge_store::{Connection, StoreError, Tx, channels, messages};
use std::path::Path;
use std::sync::Arc;

/// The ask whether the lead may read your code, to be put with the factory.
#[derive(Debug)]
pub struct Asking {
    ask: ReadCodeAsk,
    notice_id: String,
}

impl Asking {
    /// About the folder `code` of the new factory at `factory`; `None` if
    /// there's nothing in it to read.
    pub async fn about(
        daemon: &Daemon,
        factory: &Path,
        code: &Folder,
    ) -> anyhow::Result<Option<Self>> {
        let (folder, factory) = (code.path.clone(), factory.to_path_buf());
        let holds = tokio::task::spawn_blocking(move || holds_code(&folder, &factory)).await;
        // One that can't be looked at may hold some.
        if !holds.unwrap_or(true) {
            return Ok(None);
        }
        Ok(Some(Self {
            ask: ReadCodeAsk {
                bot: Slug::new(LEAD)?,
                folder: from_home(&code.path),
            },
            notice_id: daemon.ids.new_uuid().to_string(),
        }))
    }

    /// Put it in the factory's chat, which is made here if it isn't there.
    pub fn put(&self, tx: &mut Tx<'_>) -> Result<(), StoreError> {
        channels::of_lead(tx, None)?;
        let ask = Ask::ReadCode(self.ask.clone());
        let new = NewApproval {
            ask: &ask,
            run_id: None,
            call_key: None,
            requested_by: "forge",
            channel: Some(LEAD_CHAT),
        };
        let id = approvals::ask(tx, new)?.id;
        let what = self.ask.what();
        let text =
            format!("{what} It's in Waiting (approval {id}); nothing runs until you answer.");
        let about = Notice::Asks { id, what };
        post_approval_notice(
            tx,
            &self.notice_id,
            LEAD_CHAT,
            &text,
            None,
            "factory",
            &about,
        )
    }
}

/// Whether anything but hidden files is in `folder`, by the names in it. The
/// new factory may be in there: it's no code.
fn holds_code(folder: &Path, factory: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return true;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        !is_hidden && entry.path() != factory
    })
}

/// The lead's first run, to be queued in the write that keeps your answer.
pub struct FirstRun {
    id: String,
    loaded: Arc<Loaded>,
    places: Workplaces,
    you: Option<Slug>,
    secrets: Redactor,
    may_read: YesNo,
}

impl FirstRun {
    pub async fn new(
        daemon: &Daemon,
        host: &FactoryHost,
        loaded: Arc<Loaded>,
        may_read: YesNo,
    ) -> Self {
        Self {
            id: daemon.ids.new_uuid().to_string(),
            loaded,
            places: host.workplaces(),
            you: daemon.me.handle(),
            secrets: redaction::for_factory(daemon, host).await,
            may_read,
        }
    }

    /// Queue it, begun by Forge's `notice` of your answer. None if there was
    /// a run before: you've written to the lead already, and your answer
    /// starts nothing.
    pub fn queue(&self, tx: &mut Tx<'_>, notice: &str) -> Result<Option<Run>, StoreError> {
        if !runs::list(tx.conn(), 1)?.is_empty() {
            return Ok(None);
        }
        let lead = self.loaded.factory.team().lead.as_str();
        let main = &self.places.projects().main().name;
        let place = self.places.find(main.as_str());
        let place = place.map_err(StoreError::Conflict)?;
        let (budget, budget_tokens) = budgets_for(&self.loaded.factory, lead);
        let opening = self.opening(tx, lead, main, &place)?;
        let new = NewRun {
            id: &self.id,
            bot: lead,
            channel: LEAD_CHAT,
            authorization: Authorization::YouApproved,
            mode: RunMode::Interactive,
            workspace: place.checkout(),
            started_by: StartedBy::Message(notice),
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: main.as_str(),
            workspace_path: place.path(),
        };
        opening.queue(tx, new).map(Some)
    }

    /// What it starts from: its task, as nobody has written anything yet.
    fn opening(
        &self,
        tx: &Tx<'_>,
        lead: &str,
        main: &Slug,
        place: &Workplace,
    ) -> Result<Opening, StoreError> {
        let basis = Basis {
            factory: &self.loaded.factory,
            bot: self.loaded.bot(lead)?,
            mode: RunMode::Interactive,
            work: Work::on(self.places.projects(), main.as_str(), place.checkout()),
            you: self.you.as_ref(),
            history: &[],
            request: "",
            secrets: &self.secrets,
        };
        let mut opening = Opening::of(tx.conn(), &basis)?;
        opening.push(ChatMessage::user(task(self.may_read)));
        Ok(opening)
    }
}

/// What the lead is asked to do in its first run.
fn task(may_read: YesNo) -> String {
    let first = match may_read {
        YesNo::Yes => {
            "The person said yes to you reading the files and the Git history of their project. \
             Read enough of it to know what it is: how it's laid out, what its README says, \
             whether it has tests, what was changed last. Then reply in a few sentences: what \
             the project is, and what they want help with first."
        }
        YesNo::No => {
            "The person doesn't want you to read their code now, so read none of it in this run. \
             Reply in a few sentences: that you haven't read the code, and what they want help \
             with first, and what the code does."
        }
    };
    format!(
        "forge: This factory is new. You're its only bot, and nobody has written to you yet: this \
         run begins the conversation.\n{first}\nAsk in plain words in your reply, not with \
         `ask_you`, and end there. You can't propose a project or a bot in this run, as the person \
         hasn't asked you for anything. Their reply starts the run in which you can."
    )
}

/// Keep your yes for a first run that hasn't started, if forged was killed
/// after your answer was stored and before `local.toml` was written. It
/// keeps what the ask said and no more, and nothing twice.
pub async fn keep_yes(host: &FactoryHost) {
    let lead = match host.store.read(said_yes_to).await {
        Ok(Some(lead)) => lead,
        Ok(None) => return,
        Err(e) => {
            return tracing::error!(factory = %host.id, error = %e, "your answer can't be read");
        }
    };
    if let Err(e) = host.local.grant_all(&lead, ReadCodeAsk::grants()) {
        tracing::error!(factory = %host.id, error = %e, "your yes to reading isn't kept");
    }
}

/// The lead you let read your code, if its first run is still to start.
fn said_yes_to(conn: &Connection) -> Result<Option<Slug>, StoreError> {
    let first = runs::by_number(conn, 1)?;
    let waits = |run: &Run| run.status == RunStatus::Queued && run.running_ms == 0;
    let Some(notice) = first.filter(waits).and_then(|run| run.trigger_message) else {
        return Ok(None);
    };
    let notice = messages::get(conn, &notice)?.and_then(|message| message.approval);
    let Some(Notice::Answers { id }) = notice else {
        return Ok(None);
    };
    Ok(match approvals::get(conn, id)? {
        Some(asked) if asked.status == ApprovalStatus::Approved => match asked.ask {
            Ask::ReadCode(ask) => Some(ask.bot),
            _ => None,
        },
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_holds_code_if_anything_but_hidden_files_and_the_factory_is_in_it() {
        let code = tempfile::tempdir().unwrap();
        let factory = code.path().join("forge");
        let holds = || holds_code(code.path(), &factory);
        assert!(!holds(), "it's empty");
        std::fs::create_dir(code.path().join(".git")).unwrap();
        std::fs::write(code.path().join(".DS_Store"), "").unwrap();
        std::fs::create_dir(&factory).unwrap();
        assert!(!holds(), "a new repository, with the new factory in it");
        std::fs::write(code.path().join("README.md"), "").unwrap();
        assert!(holds());
        assert!(holds_code(&code.path().join("gone"), &factory), "unknown");
    }

    #[test]
    fn the_first_run_is_told_whether_it_may_read_and_that_it_proposes_nothing() {
        let (yes, no) = (task(YesNo::Yes), task(YesNo::No));
        assert!(yes.contains("said yes to you reading"), "{yes}");
        assert!(no.contains("read none of it in this run"), "{no}");
        for told in [yes, no] {
            assert!(told.contains("what they want help with first"), "{told}");
            assert!(told.contains("not with `ask_you`"), "{told}");
            assert!(
                told.contains("You can't propose a project or a bot"),
                "{told}"
            );
        }
    }
}
