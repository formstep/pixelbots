//! The HTTP client Forge reaches a server with.

/// The most redirects a request is sent on by.
const MAX_REDIRECTS: usize = 5;

/// The client the server at `url` is reached with.
///
/// It goes past any proxy for one on this Mac (see [`crate::here`]). It
/// follows a redirect only within the server's own address: one that sends
/// a request on elsewhere would send what a bot wrote to an address you
/// never connected.
pub fn client(url: &str) -> reqwest::Result<reqwest::Client> {
    let within = reqwest::redirect::Policy::custom(|attempt| {
        let before = attempt.previous();
        if before.len() > MAX_REDIRECTS {
            return attempt.error("it keeps sending requests on");
        }
        let from = before.last().map(reqwest::Url::origin);
        if from == Some(attempt.url().origin()) {
            attempt.follow()
        } else {
            attempt.error("it sends requests on to another address")
        }
    });
    let mut building = reqwest::Client::builder().redirect(within);
    if forge_core::address::on_this_mac(url) {
        building = building.no_proxy();
    }
    building.build()
}
