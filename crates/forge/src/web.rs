//! Opening a web page in your browser: an MCP server's sign-in page, for
//! `/connect` and `forge mcp connect`.

use std::process::{Command, Stdio};

/// Whether `page` is a web address: the only kind Forge opens, so a page
/// can't name a file, a script or one of `open`'s own options.
pub fn is_web_page(page: &str) -> bool {
    page.starts_with("https://") || page.starts_with("http://")
}

/// Open `page` in your browser, without waiting for it. Anything but a web
/// address is left alone; forged checked the page before sending it, and
/// this checks again.
pub fn open(page: &str) {
    if is_web_page(page) {
        let _ = Command::new("open")
            .arg(page)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_address_is_opened() {
        assert!(is_web_page("https://auth.example/authorize?x=1"));
        assert!(is_web_page("http://127.0.0.1:4000/authorize"));
        for not in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "-a Calculator",
            "/Applications/Calculator.app",
            " https://auth.example",
            "",
        ] {
            assert!(!is_web_page(not), "{not}");
        }
    }
}
