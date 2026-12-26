//! A run's calls of its project's files (ADR 55): what they read comes from
//! the store, and what they write goes in with the call's result.

use super::Agent;
use crate::tools::project_files::{self, Writer};
use crate::tools::{Outcome, ProjectFileCall};

impl Agent {
    /// List, read or check what to write. The project is the run's own.
    pub(super) async fn project_file(&self, call: ProjectFileCall) -> Outcome {
        let secrets = self.secrets().await;
        let by = Writer {
            project: self.run.project.clone(),
            bot: self.run.bot.clone(),
            run_id: self.run.id.clone(),
            may_be_setup: self.may_be_setup(),
        };
        let done = self.host.store.read(move |c| match call {
            ProjectFileCall::List => project_files::list(c, &by.project, &secrets),
            ProjectFileCall::Read(args) => project_files::read(c, &by.project, &args, &secrets),
            ProjectFileCall::Write(args) => project_files::write(c, by, args, &secrets),
            ProjectFileCall::Remove(args) => Ok(project_files::remove(by, &args)),
        });
        done.await.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a project file can't be read");
            Outcome::refused("The project's files can't be read now; Forge logged why.")
        })
    }
}
