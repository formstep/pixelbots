//! The clipboard, which text you select goes to.

use std::io::Write;
use std::process::{Command, Stdio};

/// Put `text` on the clipboard. Waits for the program that does it: not
/// for the thread that draws.
pub fn copy(text: &str) -> std::io::Result<()> {
    // Without a locale it would take the text for another encoding's.
    let mut program = Command::new("pbcopy")
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut input) = program.stdin.take() {
        input.write_all(text.as_bytes())?;
    }
    let done = program.wait()?;
    if done.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("pbcopy {done}")))
    }
}
