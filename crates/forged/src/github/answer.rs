//! What GitHub answers a request: read up to a bound, and what its status
//! means for Forge.

use super::GithubError;
use std::fmt::Write as _;
use std::time::Duration;

/// The most pages one listing reads.
pub const MAX_PAGES: u32 = 10;
/// The most bytes one answer is read for.
const MAX_BODY: usize = 8 << 20;
/// How much of what GitHub says of a failure is kept.
const MAX_SAID: usize = 300;
/// How long to wait when GitHub limits Forge and doesn't say.
const LIMITED_FOR: Duration = Duration::from_secs(60);

/// An answer that went well, or GitHub's `304 Not Modified`.
pub struct Answer {
    status: u16,
    etag: Option<String>,
    body: Vec<u8>,
}

impl Answer {
    /// Send `request` and read its answer. One that failed is an error,
    /// with what GitHub said cleared of `token`.
    pub async fn of(request: reqwest::RequestBuilder, token: &str) -> Result<Self, GithubError> {
        let mut response = request.send().await.map_err(|e| unanswered(&e, token))?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            let value = response.headers().get(name)?;
            value.to_str().ok().map(str::to_string)
        };
        let etag = header("etag");
        let wait = header("retry-after")
            .and_then(|s| s.parse().ok())
            .map(Duration::from_secs)
            .or_else(|| {
                let spent = header("x-ratelimit-remaining").is_some_and(|left| left == "0");
                let reset: i64 = header("x-ratelimit-reset")?.parse().ok()?;
                let now = jiff::Timestamp::now().as_second();
                spent.then(|| Duration::from_secs(u64::try_from(reset - now).unwrap_or(0)))
            });
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| unanswered(&e, token))? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(GithubError::TooLong);
            }
            body.extend_from_slice(&chunk);
        }
        match status {
            200..=299 | 304 => Ok(Self { status, etag, body }),
            403 | 429 if wait.is_some() || status == 429 => {
                Err(GithubError::Limited(wait.unwrap_or(LIMITED_FOR)))
            }
            401 | 403 => Err(GithubError::Refused),
            404 => Err(GithubError::NotFound),
            _ => Err(GithubError::Said {
                status,
                said: said(&body, token),
            }),
        }
    }

    /// Whether GitHub said nothing changed since the tag Forge sent.
    pub fn unchanged(&self) -> bool {
        self.status == 304
    }

    pub fn etag(&self) -> Option<String> {
        self.etag.clone()
    }

    pub fn read<T: serde::de::DeserializeOwned>(&self) -> Result<T, GithubError> {
        serde_json::from_slice(&self.body).map_err(|e| GithubError::Unreadable(e.to_string()))
    }
}

/// Why a request didn't get an answer, without the token.
fn unanswered(e: &reqwest::Error, token: &str) -> GithubError {
    let why = if e.is_timeout() {
        "it didn't answer in time".to_string()
    } else {
        e.to_string()
    };
    GithubError::Unreachable(cleared(&why, token))
}

/// GitHub's `message`, or its body, cleared of the token and of control
/// characters, on one line, cut short.
fn said(body: &[u8], token: &str) -> String {
    let text = String::from_utf8_lossy(body);
    let message = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| text.into_owned());
    let printable: String = message
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    let one_line = printable.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleared = cleared(&one_line, token);
    match cleared.char_indices().nth(MAX_SAID) {
        Some((at, _)) => format!("{}…", &cleared[..at]),
        None => cleared,
    }
}

fn cleared(text: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_string();
    }
    text.replace(token, forge_core::redact::MARK)
}

/// `text` as a query's value: anything but letters, digits and `-._~`
/// encoded.
pub fn query(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A branch's name as a part of a path: encoded as a query's value is, so
/// a `/` in it stays in it.
pub fn path_part(text: &str) -> String {
    query(text)
}

/// Refuse a commit that isn't a full hex SHA: it goes into an address.
pub fn check_sha(sha: &str) -> Result<(), GithubError> {
    let hex = sha
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if hex && matches!(sha.len(), 40 | 64) {
        Ok(())
    } else {
        Err(GithubError::Said {
            status: 0,
            said: "that isn't a commit's full SHA".into(),
        })
    }
}
