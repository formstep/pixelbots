//! Web addresses Forge sends a credential to or opens.

/// Whether what's sent to `address` stays private on the way: https, or
/// http to this Mac.
///
/// It's read with the parser the request goes out with (the `url` crate,
/// as reqwest reads it), so the host checked is the host reached:
/// `http://evil.example\\@127.0.0.1/` goes to `evil.example`.
pub fn keeps_secrets(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|parsed| match parsed.scheme() {
        "https" => true,
        "http" => loopback(&parsed),
        _ => false,
    })
}

/// Whether `address` is on this Mac, read as [`keeps_secrets`] reads it.
pub fn on_this_mac(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|parsed| loopback(&parsed))
}

fn loopback(address: &url::Url) -> bool {
    match address.host() {
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{keeps_secrets, on_this_mac};

    #[test]
    fn only_https_or_http_to_this_mac_keeps_a_secret() {
        for private in [
            "https://mcp.example/mcp",
            "http://localhost:4000/mcp",
            "http://127.0.0.1/mcp",
            "http://[::1]:4000/mcp",
            "HTTP://LOCALHOST/mcp",
        ] {
            assert!(keeps_secrets(private), "{private}");
        }
        for open in [
            "http://mcp.example/mcp",
            "http://127.0.0.1.evil.example/mcp",
            // Each read the way the request reads it: the host is evil.
            "http://evil.example\\@127.0.0.1/mcp",
            "http://localhost.evil.example/mcp",
            "ftp://localhost/mcp",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "not a url",
            "",
        ] {
            assert!(!keeps_secrets(open), "{open}");
        }
    }

    #[test]
    fn this_mac_is_told_from_elsewhere() {
        for here in [
            "http://localhost:4000/mcp",
            "https://localhost/mcp",
            "http://127.0.0.1:9/mcp",
            "http://[::1]/mcp",
        ] {
            assert!(on_this_mac(here), "{here}");
        }
        for elsewhere in [
            "https://mcp.example/mcp",
            "http://192.168.1.4/mcp",
            "http://evil.example\\@127.0.0.1/mcp",
            "http://localhost.evil.example/mcp",
            "not a url",
        ] {
            assert!(!on_this_mac(elsewhere), "{elsewhere}");
        }
    }
}
