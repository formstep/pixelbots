//! What forged was given as it started, beside stdin, stdout and stderr:
//! nothing it knows of, so it's closed. `forge` starts forged with whatever
//! its terminal left open, and each program forged starts would get it too.
//! What forged opens itself is [`forge_core::descriptors`]' to keep.

use anyhow::Context;
use nix::errno::Errno;

/// Where the open descriptors of the process that looks are listed.
const OPEN: &str = "/dev/fd";

/// Close every descriptor above stderr. Before forged opens anything: what's
/// open is taken as given.
pub fn close() -> anyhow::Result<()> {
    let listed = std::fs::read_dir(OPEN)
        .and_then(|entries| {
            let names = entries.map(|entry| entry.map(|e| e.file_name()));
            names.collect::<std::io::Result<Vec<_>>>()
        })
        .with_context(|| format!("can't list {OPEN}, for what forged was given"))?;
    let given = listed
        .iter()
        .filter_map(|name| name.to_str()?.parse::<i32>().ok())
        .filter(|&number| number > 2);
    for number in given {
        match nix::unistd::close(number) {
            // The list's own, closed since.
            Ok(()) | Err(Errno::EBADF) => {}
            Err(e) => {
                return Err(e).with_context(|| format!("can't close descriptor {number}"));
            }
        }
    }
    Ok(())
}
