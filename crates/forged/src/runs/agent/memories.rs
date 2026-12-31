//! A run's calls about its bot's memories (spec §5.3). They may be of any
//! project, so they're checked and shown without the secrets of each. What
//! is saved, dropped or judged is written with the call's result.

use super::Agent;
use crate::tools::memory::{self, Keeper, find, judge};
use crate::tools::{DropMemoryArgs, FindMemoriesArgs, JudgeMemoriesArgs, Outcome, SaveMemoryArgs};
use forge_core::redact::Redactor;
use forge_store::{Connection, StoreError};

impl Agent {
    pub(super) async fn save_memory(&self, args: SaveMemoryArgs) -> Outcome {
        let by = self.keeper();
        self.with_memories(move |conn, secrets| memory::save(conn, &args, by, secrets))
            .await
    }

    pub(super) async fn drop_memory(&self, args: DropMemoryArgs) -> Outcome {
        let secrets = self.factory_secrets().await;
        memory::drop_one(&args, self.keeper(), &secrets)
    }

    pub(super) fn judge_memories(&self, args: JudgeMemoriesArgs) -> Outcome {
        judge::judge(args, self.keeper())
    }

    pub(super) async fn find_memories(&self, args: FindMemoriesArgs) -> Outcome {
        let bot = self.run.bot.clone();
        self.with_memories(move |conn, secrets| find::find(conn, &bot, &args, secrets))
            .await
    }

    /// This run, as what saves, drops or judges its bot's memories.
    fn keeper(&self) -> Keeper {
        Keeper {
            bot: self.run.bot.clone(),
            run_id: self.run.id.clone(),
        }
    }

    async fn with_memories(
        &self,
        read: impl FnOnce(&Connection, &Redactor) -> Result<Outcome, StoreError> + Send + 'static,
    ) -> Outcome {
        let secrets = self.factory_secrets().await;
        let read = self.host.store.read(move |conn| read(conn, &secrets));
        read.await.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "memories can't be read");
            Outcome::refused("Your memories can't be read now; Forge logged why.")
        })
    }
}
