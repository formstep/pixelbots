//! `forge browser read` (ADR 37): pages a bot has read in a Chrome of yours,
//! on the sites you let Forge Reader open.

use super::Agent;
use crate::browser::shown;
use crate::reader::{Page, ReadError};
use crate::tools::Outcome;
use crate::tools::command::browser::taints;
use forge_core::browser::PageUrl;
use forge_core::redact::Redactor;
use std::collections::BTreeSet;
use std::time::Duration;
use tokio::time::Instant;

/// The most characters all pages of one `read` give a bot.
const MAX_TEXT: usize = 100_000;

impl Agent {
    /// Read `urls` one after another, for at most the run's tool time. Every
    /// page Chrome opened taints the run with the result, one that failed
    /// too.
    pub(super) async fn read_pages(&self, urls: &[PageUrl]) -> Outcome {
        let secrets = self.secrets().await;
        let limit = Duration::from_millis(self.budget.limits.tool_timeout_ms);
        let until = Instant::now() + limit;
        let mut outside = BTreeSet::new();
        let mut parts = Vec::new();
        let mut any = false;
        for url in urls {
            let mut opened = false;
            let read = async {
                let page = self.daemon.reader.open(url, None).await?;
                opened = true;
                page.page().await
            };
            let read = tokio::select! {
                read = read => Ok(read),
                () = self.control.cancelled() => Err("Stopped.".to_string()),
                () = tokio::time::sleep_until(until) => Err(format!(
                    "The rest weren't read: the pages took longer than {} s.",
                    limit.as_secs()
                )),
            };
            if opened {
                outside.insert(url.host().to_string());
            }
            match read {
                Ok(read) => {
                    any |= read.is_ok();
                    parts.push(told(url, read, &secrets, MAX_TEXT / urls.len()));
                }
                Err(stopped) => {
                    parts.push(stopped);
                    break;
                }
            }
        }
        let text = parts.join("\n\n");
        let mut outcome = if any {
            Outcome::done(text, None)
        } else {
            Outcome::refused(text)
        };
        outcome.taints = taints(&outside, &secrets);
        outcome
    }
}

/// What the bot is told of a page, in at most about `most` characters.
fn told(url: &PageUrl, read: Result<Page, ReadError>, secrets: &Redactor, most: usize) -> String {
    let page = match read {
        Ok(page) => page,
        Err(why) => return shown(&format!("{url} wasn't read: {why}."), secrets, most),
    };
    let status = match page.status {
        None | Some(200) => String::new(),
        Some(status) => format!("The site answered with status {status}.\n"),
    };
    let Page {
        url, title, text, ..
    } = page;
    shown(
        &format!("Page: {url}\nTitle: {title}\n{status}\n{text}"),
        secrets,
        most,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str, status: u16) -> Page {
        Page {
            url: "https://example.com/a".into(),
            title: "A".into(),
            status: Some(status),
            text: text.into(),
        }
    }

    #[test]
    fn a_secret_goes_before_the_page_is_cut() {
        let url = PageUrl::parse("https://example.com/a").unwrap();
        let secret = "s3cr3t-value-of-forge";
        let secrets = Redactor::new([secret.to_string()]);
        let head = "Page: https://example.com/a\nTitle: A\n\n";
        // Cut there, the secret's start would be left.
        let most = head.len() + 5;
        let said = told(&url, Ok(page(secret, 200)), &secrets, most);
        assert_eq!(
            said,
            format!("{head}[reda\n… (cut: the rest is over {most} characters)")
        );
        let refused = Err(ReadError::Failed(format!("no {secret}")));
        let said = told(&url, refused, &secrets, MAX_TEXT);
        assert!(
            said.ends_with("Chrome didn't read it: no [redacted]."),
            "{said}"
        );
    }

    #[test]
    fn a_status_that_isnt_fine_is_said() {
        let url = PageUrl::parse("https://example.com/a").unwrap();
        let said = |status| told(&url, Ok(page("x", status)), &Redactor::default(), MAX_TEXT);
        assert!(said(404).contains("The site answered with status 404."));
        assert!(!said(200).contains("status"));
    }
}
