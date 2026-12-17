//! Sign-ins under way (`/connect` for a server that signs you in with
//! OAuth): each waits in the background for your browser to come back, and
//! whoever asked can wait for how it went.

use forge_mcp::McpError;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// How long a sign-in waits for you.
pub const WITHIN: Duration = Duration::from_secs(10 * 60);

/// How a sign-in went: `None` while it's under way.
type Outcome = Option<Result<(), String>>;

/// The sign-ins under way or just finished, one a server.
#[derive(Debug, Default)]
pub struct SignIns(Mutex<HashMap<String, Pending>>);

#[derive(Debug)]
struct Pending {
    done: watch::Receiver<Outcome>,
    task: tokio::task::AbortHandle,
    given_up: CancellationToken,
}

impl Pending {
    /// Stop waiting for it, and keep nothing it still brings: its tokens
    /// may be on their way to the store, which stopping its task doesn't
    /// stop (see [`Keeping::SignIn`](super::kept::Keeping::SignIn)).
    fn give_up(&self) {
        self.given_up.cancel();
        self.task.abort();
    }
}

impl SignIns {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Wait for `sign_in` to `account` in the background, then run `then`
    /// with how it went. One started before for the account is given up.
    /// Giving this one up cancels `given_up`: whoever keeps its tokens
    /// looks at it first.
    pub fn begin<F, Then>(
        &self,
        account: String,
        given_up: CancellationToken,
        sign_in: impl Future<Output = Result<(), McpError>> + Send + 'static,
        then: Then,
    ) where
        Then: FnOnce(Result<(), McpError>) -> F + Send + 'static,
        F: Future<Output = ()> + Send + 'static,
    {
        let (tx, done) = watch::channel(None);
        let task = tokio::spawn(async move {
            let finished = sign_in.await;
            let said = match &finished {
                Ok(()) => Ok(()),
                Err(e) => Err(e.to_string()),
            };
            then(finished).await;
            let _ = tx.send(Some(said));
        });
        let pending = Pending {
            done,
            task: task.abort_handle(),
            given_up,
        };
        if let Some(before) = self.held().insert(account, pending) {
            before.give_up();
        }
    }

    /// How the sign-in to `account` went, once it's done; `None` if none
    /// was started.
    pub async fn wait(&self, account: &str) -> Option<Result<(), String>> {
        let mut done = self.held().get(account)?.done.clone();
        Some(match done.wait_for(Option::is_some).await {
            Ok(said) => said.clone().unwrap_or(Ok(())),
            Err(_ended) => Err("the sign-in was given up".into()),
        })
    }

    /// Give up the sign-in to `account`, if one is under way.
    pub fn cancel(&self, account: &str) {
        if let Some(pending) = self.held().remove(account) {
            pending.give_up();
        }
    }
}
