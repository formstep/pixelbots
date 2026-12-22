//! Forge's GitHub client (spec §9.1, §9.3): what an automation's `pull_request`
//! trigger reads, and what a workflow's `open_pr`, `wait_checks` and `merge`
//! steps do.
//!
//! It talks only to the address the daemon was given ([`GithubConfig::api`]),
//! over https or on this Mac, with your token for one repository, which no bot
//! sees. Each request is bounded in time and bytes, a list in pages, and a
//! redirect stays at that address.

pub(crate) mod answer;
pub mod fetch;
#[cfg(test)]
mod tests;
pub mod token;

use answer::{Answer, MAX_PAGES};
use forge_core::github::Repo;
use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::time::Duration;

/// How long one request to GitHub may take.
const REQUEST_LIMIT: Duration = Duration::from_secs(30);
/// What a listing asks for at once, GitHub's most.
const PER_PAGE: u32 = 100;
/// The most one listing holds: there may be more that Forge didn't read.
const MOST_LISTED: usize = (MAX_PAGES * PER_PAGE) as usize;

/// How often a repository's pull requests are looked at: what GitHub
/// answers with "nothing changed" doesn't count against its limit.
const LOOKS_EVERY: Duration = Duration::from_secs(60);

/// Where GitHub is, for this daemon: github.com for one forged's own
/// binary starts, yours or a development one; none in tests unless one
/// gives it.
#[derive(Debug, Clone, Default)]
pub struct GithubConfig {
    /// GitHub's API.
    pub api: Option<String>,
    /// How often a repository's pull requests are looked at.
    pub looks_every: Duration,
    /// The most pull requests whose reviews one look reads; those changed
    /// later are looked at next time.
    pub reviews_a_look: usize,
}

impl GithubConfig {
    /// github.com's.
    pub fn github_com() -> Self {
        Self {
            api: Some("https://api.github.com".into()),
            looks_every: LOOKS_EVERY,
            reviews_a_look: 20,
        }
    }
}

/// Why GitHub couldn't be used. What GitHub said is cleared of the token
/// and cut short before it's here.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GithubError {
    #[error("GitHub isn't set up for this Forge")]
    NotSetUp,
    #[error("GitHub's address isn't https or on this Mac, so Forge sends it no token")]
    Address,
    #[error("GitHub can't be reached ({0})")]
    Unreachable(String),
    #[error("GitHub refused the token; connect again with one that can read the repository")]
    Refused,
    #[error("GitHub has no such repository, or the token can't see it")]
    NotFound,
    #[error("GitHub asks Forge to wait {}s", .0.as_secs().max(1))]
    Limited(Duration),
    #[error("the pull request's head moved since it was checked; nothing was merged")]
    Moved,
    #[error("GitHub said {status}: {said}")]
    Said { status: u16, said: String },
    #[error("GitHub's answer is longer than Forge reads")]
    TooLong,
    #[error("GitHub's answer can't be read ({0})")]
    Unreadable(String),
}

/// A pull request, as far as Forge reads one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    pub state: String,
    #[serde(default)]
    pub merged_at: Option<Timestamp>,
    /// When it was closed, merged or not.
    #[serde(default)]
    pub closed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub head: Side,
    pub base: Side,
    pub user: User,
}

/// One side of a pull request: its branch and commit.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Side {
    #[serde(rename = "ref")]
    pub branch: String,
    pub sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct User {
    pub login: String,
}

/// A review of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Review {
    pub id: u64,
    pub state: String,
    /// When it was given; one begun and not given yet has none.
    #[serde(default)]
    pub submitted_at: Option<Timestamp>,
    #[serde(default)]
    pub commit_id: Option<String>,
    #[serde(default)]
    pub user: Option<User>,
}

/// The pull requests changed since a look: each one whose `updated_at` is
/// later than the newest the look before saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    pub changed: Vec<PullRequest>,
    /// What the next look starts from.
    pub seen: Seen,
}

/// Where the last look left off: GitHub's tag for the first page, and the
/// newest `updated_at` it held, by GitHub's clock.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub etag: Option<String>,
    pub newest: Option<Timestamp>,
}

/// A commit's checks: those GitHub's branch protection requires, or all of
/// them if it requires none or Forge can't read which.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checks {
    pub waiting: Vec<String>,
    pub failed: Vec<String>,
    pub passed: Vec<String>,
}

/// GitHub, with your token.
#[derive(Clone)]
pub struct Github {
    http: reqwest::Client,
    api: String,
    token: String,
}

impl std::fmt::Debug for Github {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Github")
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

impl Github {
    /// GitHub at `api` (from the daemon's config, never from a repository's
    /// remote, which a bot could write), with `token`.
    pub fn new(api: &str, token: String) -> Result<Self, GithubError> {
        if !forge_core::address::keeps_secrets(api) {
            return Err(GithubError::Address);
        }
        let http =
            forge_mcp::http::client(api).map_err(|e| GithubError::Unreachable(e.to_string()))?;
        Ok(Self {
            http,
            api: api.trim_end_matches('/').to_string(),
            token,
        })
    }

    /// Check the token can read `repo`; its default branch.
    pub async fn check(&self, repo: &Repo) -> Result<String, GithubError> {
        #[derive(Deserialize)]
        struct Found {
            default_branch: String,
        }
        let found: Found = self.get(&format!("/repos/{repo}"), None).await?.read()?;
        // A branch's name is anyone's with the repository's admin to write,
        // and git lets a control character other than ASCII's through.
        if found.default_branch.chars().any(char::is_control) {
            return Err(GithubError::Unreadable(
                "its default branch has a control character in its name".into(),
            ));
        }
        Ok(found.default_branch)
    }

    /// The pull requests of `repo` changed since `seen`, newest first: the
    /// pages GitHub lists by `updated_at` until one is no newer than
    /// `seen`'s, at most [`MAX_PAGES`] of them. Of more changed at once,
    /// the older aren't looked at.
    pub async fn look(&self, repo: &Repo, seen: &Seen) -> Result<Looked, GithubError> {
        let mut changed = Vec::new();
        let mut etag = seen.etag.clone();
        for page in 1..=MAX_PAGES {
            let path = format!(
                "/repos/{repo}/pulls?state=all&sort=updated&direction=desc&per_page={PER_PAGE}&page={page}"
            );
            let tag = (page == 1).then_some(seen.etag.as_deref()).flatten();
            let answer = self.get(&path, tag).await?;
            if answer.unchanged() {
                return Ok(Looked {
                    changed,
                    seen: seen.clone(),
                });
            }
            if page == 1 {
                etag = answer.etag();
            }
            let listed: Vec<PullRequest> = answer.read()?;
            let full = listed.len() == PER_PAGE as usize;
            // GitHub's times are whole seconds: one changed in the second
            // the last look's newest did is listed again, and seen again as
            // it was.
            let newer = |pull: &PullRequest| seen.newest.is_none_or(|n| pull.updated_at >= n);
            let ends = listed.iter().any(|pull| !newer(pull));
            changed.extend(listed.into_iter().filter(newer));
            if ends || !full {
                break;
            }
        }
        let newest = changed.iter().map(|p| p.updated_at).max().or(seen.newest);
        Ok(Looked {
            changed,
            seen: Seen { etag, newest },
        })
    }

    /// The reviews of pull request `number`, in the order they were given.
    pub async fn reviews(&self, repo: &Repo, number: u64) -> Result<Vec<Review>, GithubError> {
        let path = format!("/repos/{repo}/pulls/{number}/reviews");
        self.pages(&path, |page: Vec<Review>| page).await
    }

    /// What GitHub lists at `path`, page after page up to [`MAX_PAGES`],
    /// the items of each answer taken out of it by `items`.
    async fn pages<P: DeserializeOwned, T>(
        &self,
        path: &str,
        items: impl Fn(P) -> Vec<T>,
    ) -> Result<Vec<T>, GithubError> {
        let mut all = Vec::new();
        for page in 1..=MAX_PAGES {
            let path = format!("{path}?per_page={PER_PAGE}&page={page}");
            let listed = items(self.get(&path, None).await?.read()?);
            let full = listed.len() == PER_PAGE as usize;
            all.extend(listed);
            if !full {
                break;
            }
        }
        Ok(all)
    }

    /// The open pull request from `branch` into `base`, opened now if there
    /// is none: asking again opens no second one.
    pub async fn open(
        &self,
        repo: &Repo,
        branch: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<PullRequest, GithubError> {
        if let Some(open) = self.open_from(repo, branch).await? {
            return Ok(open);
        }
        let asked = json!({ "title": title, "head": branch, "base": base, "body": body });
        match self
            .send(
                reqwest::Method::POST,
                &format!("/repos/{repo}/pulls"),
                &asked,
            )
            .await
        {
            Ok(answer) => answer.read(),
            // Opened meanwhile, by another look of Forge's or by hand.
            Err(GithubError::Said { status: 422, .. }) => self
                .open_from(repo, branch)
                .await?
                .ok_or(GithubError::Said {
                    status: 422,
                    said: "GitHub refused to open the pull request".into(),
                }),
            Err(e) => Err(e),
        }
    }

    async fn open_from(
        &self,
        repo: &Repo,
        branch: &str,
    ) -> Result<Option<PullRequest>, GithubError> {
        let head = answer::query(&format!("{}:{branch}", repo.owner()));
        let path = format!("/repos/{repo}/pulls?state=open&head={head}&per_page=1");
        let listed: Vec<PullRequest> = self.get(&path, None).await?.read()?;
        Ok(listed.into_iter().next())
    }

    /// The checks of commit `sha` that `base`'s protection requires, or all
    /// of them. Two of one name, a job two workflows have or a check and a
    /// status, count as one that passed only if both did.
    pub async fn checks(&self, repo: &Repo, base: &str, sha: &str) -> Result<Checks, GithubError> {
        #[derive(Deserialize)]
        struct Runs {
            check_runs: Vec<Run>,
        }
        #[derive(Deserialize)]
        struct Run {
            name: String,
            status: String,
            conclusion: Option<String>,
        }
        #[derive(Deserialize)]
        struct Combined {
            statuses: Vec<Status>,
        }
        #[derive(Deserialize)]
        struct Status {
            context: String,
            state: String,
        }
        /// How a check stands, the one that decides last.
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        enum Stands {
            Passed,
            Waiting,
            Failed,
        }
        answer::check_sha(sha)?;
        let required = self.required(repo, base).await?;
        let commit = format!("/repos/{repo}/commits/{sha}");
        let runs = self
            .pages(&format!("{commit}/check-runs"), |page: Runs| {
                page.check_runs
            })
            .await?;
        let statuses = self
            .pages(&format!("{commit}/status"), |page: Combined| page.statuses)
            .await?;
        // One not read may have failed.
        if [runs.len(), statuses.len()].contains(&MOST_LISTED) {
            return Err(GithubError::TooLong);
        }
        let runs = runs.into_iter().map(|run| {
            let stands = match (run.status.as_str(), run.conclusion.as_deref()) {
                ("completed", Some("success" | "neutral" | "skipped")) => Stands::Passed,
                ("completed", _) => Stands::Failed,
                _ => Stands::Waiting,
            };
            (run.name, stands)
        });
        let statuses = statuses.into_iter().map(|status| {
            let stands = match status.state.as_str() {
                "success" => Stands::Passed,
                "pending" => Stands::Waiting,
                _ => Stands::Failed,
            };
            (status.context, stands)
        });
        let mut found: Vec<(String, Stands)> = Vec::new();
        for (name, stands) in runs.chain(statuses) {
            if required.as_ref().is_some_and(|r| !r.contains(&name)) {
                continue;
            }
            match found.iter_mut().find(|(seen, _)| *seen == name) {
                Some((_, other)) if *other < stands => *other = stands,
                Some(_) => {}
                None => found.push((name, stands)),
            }
        }
        // A required check that hasn't started is waited for too.
        for name in required.into_iter().flatten() {
            if !found.iter().any(|(seen, _)| *seen == name) {
                found.push((name, Stands::Waiting));
            }
        }
        let mut checks = Checks::default();
        for (name, stands) in found {
            match stands {
                Stands::Passed => checks.passed.push(name),
                Stands::Waiting => checks.waiting.push(name),
                Stands::Failed => checks.failed.push(name),
            }
        }
        Ok(checks)
    }

    /// The checks `base`'s protection requires; `None` if it has none, or
    /// the token can't read them.
    async fn required(&self, repo: &Repo, base: &str) -> Result<Option<Vec<String>>, GithubError> {
        #[derive(Deserialize)]
        struct Required {
            #[serde(default)]
            contexts: Vec<String>,
        }
        let branch = answer::path_part(base);
        let path = format!("/repos/{repo}/branches/{branch}/protection/required_status_checks");
        match self.get(&path, None).await {
            Ok(answer) => Ok(Some(answer.read::<Required>()?.contexts).filter(|c| !c.is_empty())),
            Err(GithubError::NotFound | GithubError::Refused) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Merge pull request `number` only if its head is still `sha`, the
    /// commit that was checked: one pushed since isn't merged unchecked.
    pub async fn merge(&self, repo: &Repo, number: u64, sha: &str) -> Result<(), GithubError> {
        answer::check_sha(sha)?;
        let asked = json!({ "sha": sha, "merge_method": "squash" });
        let path = format!("/repos/{repo}/pulls/{number}/merge");
        match self.send(reqwest::Method::PUT, &path, &asked).await {
            Ok(_merged) => Ok(()),
            Err(GithubError::Said { status: 409, .. }) => Err(GithubError::Moved),
            Err(e) => Err(e),
        }
    }

    async fn get(&self, path: &str, etag: Option<&str>) -> Result<Answer, GithubError> {
        let mut request = self.request(reqwest::Method::GET, path);
        if let Some(tag) = etag {
            request = request.header(reqwest::header::IF_NONE_MATCH, tag);
        }
        Answer::of(request, &self.token).await
    }

    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<Answer, GithubError> {
        let request = self
            .request(method, path)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
        Answer::of(request, &self.token).await
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.api))
            .timeout(REQUEST_LIMIT)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header(reqwest::header::USER_AGENT, "forge")
            .bearer_auth(&self.token)
    }
}
