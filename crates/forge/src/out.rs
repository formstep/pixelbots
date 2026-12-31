//! What the command line prints: `println!` and `print!`, as the commands
//! use them.
//!
//! The standard ones panic once nobody reads what they print, as in
//! `forge runs | head -1`: Rust takes no notice of SIGPIPE. Here that's no
//! error, and the command still does all it was asked to. A command that
//! prints until it's stopped has to see it: `chat` writes through its
//! `Printer`.

use std::fmt::Arguments;
use std::io::{self, Write};

macro_rules! print {
    ($($arg:tt)*) => {
        $crate::out::print(format_args!($($arg)*))
    };
}

macro_rules! println {
    () => {
        $crate::out::print(format_args!("\n"))
    };
    ($($arg:tt)*) => {
        $crate::out::print(format_args!("{}\n", format_args!($($arg)*)))
    };
}

/// Print `text` to stdout.
///
/// # Panics
///
/// If it can't be printed though someone reads it, as the standard
/// `print!` does.
pub fn print(text: Arguments<'_>) {
    to(&mut io::stdout().lock(), text);
}

/// The columns and rows of the terminal that stdout is; none if it's no
/// terminal, or one that doesn't say.
pub fn size() -> Option<(u16, u16)> {
    let size = rustix::termios::tcgetwinsize(io::stdout()).ok()?;
    let says = size.ws_col > 0 && size.ws_row > 0;
    says.then_some((size.ws_col, size.ws_row))
}

fn to(out: &mut impl Write, text: Arguments<'_>) {
    match out.write_fmt(text) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => panic!("can't print: {e}"),
        Ok(()) | Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;

    /// Shut down, not a pipe whose reader is dropped: a program that another
    /// test starts just then has a copy of the reader and keeps it open.
    #[test]
    fn a_pipe_nobody_reads_is_no_error() {
        let (mut writer, _reader) = UnixStream::pair().expect("a pair");
        writer.shutdown(Shutdown::Write).expect("no more to read");
        let broken = writer.write_all(b"x").expect_err("nobody reads it");
        assert_eq!(broken.kind(), io::ErrorKind::BrokenPipe);
        to(&mut writer, format_args!("one\n"));
    }

    #[test]
    #[should_panic(expected = "can't print: ")]
    fn what_cant_be_printed_otherwise_is_said() {
        let mut full: &mut [u8] = &mut [];
        to(&mut full, format_args!("one\n"));
    }
}
