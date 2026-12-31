//! The test process's descriptors, noted before any runtime or forged call.
//! Only startup numbers and kinds are excused; the snapshot never grows.

use std::os::unix::fs::FileTypeExt;
use std::sync::{Mutex, MutexGuard, OnceLock};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
static GIVEN: OnceLock<Vec<String>> = OnceLock::new();

/// All tests except standalone child programs enter here before any forged
/// call or runtime. The lock also keeps their descriptor-making from overlapping.
pub fn before_forged() -> (MutexGuard<'static, ()>, &'static [String]) {
    let alone = ONE_AT_A_TIME.lock().expect("the previous check passed");
    let given = GIVEN.get_or_init(|| {
        // Keep the directory open while reading metadata; it isn't counted.
        std::fs::read_dir("/dev/fd")
            .expect("open descriptors")
            .filter_map(|entry| {
                let path = entry.expect("a descriptor entry").path();
                let number: i32 = path
                    .file_name()?
                    .to_str()?
                    .parse()
                    .expect("a descriptor number");
                if number <= 2 {
                    return None;
                }
                let kind = std::fs::metadata(&path)
                    .expect("an open descriptor")
                    .file_type();
                if kind.is_socket() {
                    Some(format!("{} is a socket", path.display()))
                } else if kind.is_fifo() {
                    Some(format!("{} is a pipe", path.display()))
                } else {
                    None
                }
            })
            .collect()
    });
    (alone, given)
}

/// These tests never close the startup descriptors or take ownership of them.
/// New sockets and pipes therefore cannot reuse the excused numbers.
pub fn newly_given(given: &[String], stdout: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter(|line| !given.iter().any(|fd| fd == line))
        .map(String::from)
        .collect()
}
