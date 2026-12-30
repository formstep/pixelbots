//! What a run's bot says, and where it goes: streamed to whoever watches,
//! posted where it writes, and with its last words the run is done.

use crate::board::{Ended as CardWork, Starter};
use crate::copies;
use crate::redaction;
use crate::requests;
use crate::runs::agent::Agent;
use crate::runs::{journal, roll_calls};
use forge_core::chat::{Asked, Writer, asked};
use forge_core::conversation::ChatMessage;
use forge_core::run::{RunMode, RunStatus};
use forge_proto::RunDelta;
use forge_store::StoreError;
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use std::sync::Arc;

impl Agent {
    /// Text the model is streaming, to whoever watches the run.
    pub(super) fn forward(&mut self, text: String) {
        // A run that answers a question says nothing in a chat, and a
        // roll call perhaps nothing: that's known when it ends.
        if self.run.mode.only_answers() {
            return;
        }
        let reply = self.replies.piece();
        // No subscriber is fine: deltas are ephemeral; the reply is stored.
        let _ = self.host.deltas.send(RunDelta {
            factory: self.host.id.clone(),
            run: u64::try_from(self.run.number).unwrap_or_default(),
            run_id: self.run.id.clone(),
            reply,
            bot: self.run.bot.clone(),
            channel: self.run.channel.clone(),
            text,
        });
    }

    /// What the bot said, its reply number `reply`: where it writes and in
    /// the run's journal.
    pub(super) async fn said(&mut self, text: &str, reply: u32) -> Result<(), StoreError> {
        let message = ChatMessage::assistant(text);
        // A run that answers a question answers the bot that asked (spec
        // §5.5): only its journal keeps what it says, and its mentions ask
        // nobody, since it can't start work. What a roll call says is posted
        // as it ends, if it's its last word (`complete`).
        if self.run.mode.only_answers() {
            return self.journal(message).await;
        }
        let message_id = self.daemon.ids.new_uuid().to_string();
        let asks = self.asks(text);
        let (ids, run, said) = (
            Arc::clone(&self.daemon.ids),
            self.run.clone(),
            text.to_string(),
        );
        let stored = message.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                journal::append(tx, &run.id, &stored)?;
                let said = messages::insert(tx, reply_of(&run, &message_id, &said, reply))?;
                requests::ask(tx, ids.as_ref(), &run, &asks, &said)
            })
            .await?;
        self.conversation.push(message);
        Ok(())
    }

    /// What the run's words `text` ask (spec §5.5, §6.2): the bots of the
    /// factory as the run started with it that they mention but its own,
    /// and you (`@you`, or your handle unless a bot has that id).
    pub(in crate::runs) fn asks(&self, text: &str) -> Asked {
        let by = Writer::Bot(&self.run.bot);
        asked(&self.loaded.factory, text, by, |m| {
            self.daemon.me.is(m, |_| false)
        })
    }

    /// The run is done, with `last_words`. A roll call posts them now,
    /// unless they say that it has nothing to say; whoever they mention is
    /// asked nothing.
    pub(super) async fn complete(&self, last_words: &str) -> Result<(), StoreError> {
        let answer = match self.run.mode {
            RunMode::RollCall => roll_calls::reply(last_words),
            _ => None,
        };
        let (run, ids) = (self.run.clone(), Arc::clone(&self.daemon.ids));
        let current = self.host.loaded().ok();
        let starter = self.goes_on_with_its_card().await;
        let left = copies::left::completing(&self.daemon, &self.host, &run).await?;
        let (follows, left) = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                if let Some(text) = &answer
                    && crate::reports::may_post(tx, &run, current.as_deref(), text)?
                    && crate::findings::may_post(&run, current.as_deref(), text)
                {
                    let id = ids.new_uuid().to_string();
                    messages::insert(tx, reply_of(&run, &id, text, 0))?;
                }
                let run = roll_calls::end(tx, ids.as_ref(), &run.id, RunStatus::Completed, None)?;
                // Before you're asked whether it's done, as that says how
                // its copy is.
                if let Some(left) = &left {
                    left.record(tx)?;
                }
                let follows = match (starter, run.card) {
                    (Some(starter), Some(card)) => {
                        starter.after_work(tx, card, CardWork::Run(&run))?
                    }
                    _ => None,
                };
                Ok((follows, left))
            })
            .await?;
        if let Some(left) = left {
            left.land(&self.daemon, &self.host).await;
        }
        if let Some(work) = follows {
            let run = work.run().into_iter().collect();
            crate::board::drive(&self.daemon, &self.host, run);
        }
        Ok(())
    }

    /// What starts the run that follows this one, or asks whether its card
    /// is done, if it's a card's own: a workflow's step isn't, as its
    /// workflow run ends when it does.
    async fn goes_on_with_its_card(&self) -> Option<Starter> {
        if self.run.card.is_none() || self.run.workflow_run.is_some() {
            return None;
        }
        let secrets = redaction::for_factory(&self.daemon, &self.host).await;
        match Starter::new(&self.daemon, &self.host, secrets) {
            Ok(starter) => Some(starter),
            Err(why) => {
                tracing::error!(run = self.run.number, %why, "nothing can follow a card's run");
                None
            }
        }
    }
}

/// `run`'s reply number `reply`, saying `text` where it writes, as the
/// message `id`.
fn reply_of<'a>(run: &'a Run, id: &'a str, text: &'a str, reply: u32) -> NewMessage<'a> {
    NewMessage {
        id,
        channel: &run.channel,
        author: &run.bot,
        author_kind: "bot",
        trust: "bot",
        text,
        run_id: Some(&run.id),
        reply: Some(reply),
        visibility: forge_core::chat::Visibility::All,
        approval: None,
    }
}
