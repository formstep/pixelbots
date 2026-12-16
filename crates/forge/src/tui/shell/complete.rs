//! What a `!` line could become (spec §6.5): the programs on your `$PATH`
//! for a command's first word, files and folders for the words after it,
//! and whole commands from your shell's history that start as the line
//! does.
//!
//! It only reads, and only this Mac: folders, `$PATH` and the history
//! file. Nothing typed is run and no shell is started, so your rc files
//! are never sourced. `$PATH` and the history are read once, off the key
//! path, and kept in this TUI's memory; history can hold secrets, so it is
//! only ever shown to you here, never sent to forged or to a bot, and
//! `FORGE_SHELL_HISTORY` names another file or, empty, turns it off.

use crate::tui::completion::{Item, Kind};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The most words or files offered at once.
const WORDS: usize = 50;
/// The most history lines offered at once.
const HISTORY_LINES: usize = 3;
/// How much of the end of the history file is read.
const HISTORY_BYTES: u64 = 512 * 1024;
/// The most history commands kept.
const HISTORY_KEPT: usize = 2000;
/// The most entries of a folder looked at, so a huge one stays quick.
const FOLDER_ENTRIES: usize = 20_000;

/// Words after which another command starts.
const BEFORE_A_COMMAND: [&str; 12] = [
    "|", "||", "&&", ";", "&", "sudo", "time", "exec", "command", "nohup", "xargs", "env",
];

/// What completions are made from, read once.
#[derive(Debug, Default)]
pub struct Sources {
    /// The names of the programs on `$PATH`, sorted.
    programs: Vec<String>,
    /// Commands from your shell's history, newest first, each once.
    history: Vec<String>,
    home: Option<PathBuf>,
}

impl Sources {
    /// Read `$PATH` and your shell's history file.
    pub fn load() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let path = std::env::var_os("PATH").unwrap_or_default();
        let named = HistoryNamed {
            by_forge: std::env::var_os("FORGE_SHELL_HISTORY"),
            by_shell: std::env::var_os("HISTFILE"),
            shell: std::env::var_os("SHELL"),
        };
        let history = history_file(&named, home.as_deref());
        Self::from(&path, history.as_deref(), home)
    }

    /// The programs in the folders of `path`, and the commands in the
    /// history file, if there is one.
    pub fn from(path: &OsStr, history: Option<&Path>, home: Option<PathBuf>) -> Self {
        let mut programs: Vec<String> = std::env::split_paths(path)
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flat_map(|entries| entries.flatten().take(FOLDER_ENTRIES))
            .filter(|entry| runs(&entry.path()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| shows(name))
            .collect();
        programs.sort_unstable();
        programs.dedup();
        Self {
            programs,
            history: history.map(read_history).unwrap_or_default(),
            home,
        }
    }
}

/// What the environment says about where the history is.
#[derive(Debug, Default)]
struct HistoryNamed {
    /// `FORGE_SHELL_HISTORY`.
    by_forge: Option<OsString>,
    /// `HISTFILE`.
    by_shell: Option<OsString>,
    /// `SHELL`.
    shell: Option<OsString>,
}

/// Where your shell keeps its history: `FORGE_SHELL_HISTORY` if set (empty
/// for none), else `$HISTFILE`, else where zsh or bash keep it.
fn history_file(named: &HistoryNamed, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(file) = &named.by_forge {
        return (!file.is_empty()).then(|| PathBuf::from(file));
    }
    if let Some(file) = named.by_shell.as_ref().filter(|f| !f.is_empty()) {
        return Some(PathBuf::from(file));
    }
    let shell = named.shell.as_ref()?;
    let file = match Path::new(shell).file_name()?.to_str()? {
        "zsh" => ".zsh_history",
        "bash" => ".bash_history",
        _ => return None,
    };
    Some(home?.join(file))
}

/// The commands at the end of a zsh or bash history file, newest first,
/// each once. A file that can't be read has none.
fn read_history(path: &Path) -> Vec<String> {
    let Ok(text) = tail_of(path, HISTORY_BYTES) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut continued = false;
    let mut commands = Vec::new();
    for line in text.lines() {
        // A command over several lines isn't one to offer on one.
        let part = std::mem::replace(&mut continued, line.ends_with('\\'));
        if part || continued {
            continue;
        }
        // zsh's extended format is `: <time>:<seconds>;<command>`.
        let command = match line.strip_prefix(": ").and_then(|l| l.split_once(';')) {
            Some((_, command)) => command,
            None => line,
        }
        .trim();
        if !command.is_empty() && shows(command) {
            commands.push(command.to_string());
        }
    }
    commands.reverse();
    commands.retain(|c| seen.insert(c.clone()));
    commands.truncate(HISTORY_KEPT);
    commands
}

/// The last `most` bytes of a file as text, from the first whole line.
fn tail_of(path: &Path, most: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let cut = len > most;
    if cut {
        file.seek(SeekFrom::Start(len - most))?;
    }
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let whole = match text.split_once('\n') {
        Some((_, rest)) if cut => rest,
        _ => &text,
    };
    Ok(whole.to_string())
}

/// Whether a name or a command can be shown and typed as it is: nothing
/// that moves the cursor or that the file's encoding garbled.
fn shows(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || c == char::REPLACEMENT_CHARACTER)
}

/// Whether `path` is a file you could run.
fn runs(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The word being typed at the end of a `!` line.
#[derive(Debug, PartialEq, Eq)]
struct Word<'a> {
    /// The byte of the line it starts at.
    from: usize,
    /// As typed, with its escapes.
    typed: &'a str,
    /// Whether it names a command: the first word, or one after `|`,
    /// `&&`, `;` and the like.
    command: bool,
}

/// The word at the end of `line`; none inside a quote, which isn't
/// completed.
fn last_word(line: &str) -> Option<Word<'_>> {
    let (mut start, mut command) = (None, true);
    let (mut quote, mut escaped) = (None, false);
    for (i, c) in line.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        if c.is_whitespace() {
            if let Some(from) = start.take() {
                command = BEFORE_A_COMMAND.contains(&&line[from..i]);
            }
            continue;
        }
        start.get_or_insert(i);
        match c {
            '\\' => escaped = true,
            '\'' | '"' => quote = Some(c),
            _ => {}
        }
    }
    if quote.is_some() {
        return None;
    }
    let from = start.unwrap_or(line.len());
    Some(Word {
        from,
        typed: &line[from..],
        command,
    })
}

/// `typed` without its backslashes: what it names.
fn unescaped(typed: &str) -> String {
    let mut out = String::new();
    let mut chars = typed.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

/// `name` as you'd type it for the shell to read it as one word.
fn escaped(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if !(c.is_alphanumeric() || "_-./,:@%+=".contains(c)) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What `line` (what follows `!`) could become, when it runs in `folder`:
/// history that starts as it does, then what its last word could be.
/// Each item's `from` is a byte of `line`.
pub fn complete(line: &str, folder: &Path, sources: &Sources) -> Vec<Item> {
    let mut items = history(line, sources);
    let Some(word) = last_word(line) else {
        return items;
    };
    // A quote, a variable or a pattern is the shell's to read, not ours.
    if word.typed.contains(['\'', '"', '$', '`', '*', '?', '[']) {
        return items;
    }
    if word.command && !word.typed.contains('/') {
        items.extend(programs(&word, sources));
    } else {
        items.extend(paths(&word, folder, sources.home.as_deref()));
    }
    items
}

/// The newest history commands that start as the line does.
fn history(line: &str, sources: &Sources) -> Vec<Item> {
    let typed = line.trim_start();
    if typed.is_empty() {
        return Vec::new();
    }
    let from = line.len() - typed.len();
    sources
        .history
        .iter()
        .filter(|command| command.starts_with(typed) && command.as_str() != typed)
        .take(HISTORY_LINES)
        .map(|command| Item {
            from,
            insert: command.clone(),
            label: command.clone(),
            about: "history".into(),
            kind: Kind::History,
        })
        .collect()
}

/// The programs on `$PATH` the word starts, the shortest names first:
/// `gi` is more often `git` than `gif2webp`.
fn programs(word: &Word<'_>, sources: &Sources) -> Vec<Item> {
    let wanted = unescaped(word.typed);
    if wanted.is_empty() {
        return Vec::new();
    }
    let first = sources
        .programs
        .partition_point(|p| p.as_str() < wanted.as_str());
    let mut found: Vec<&String> = sources.programs[first..]
        .iter()
        .take_while(|p| p.starts_with(&wanted))
        .collect();
    found.sort_by_key(|name| name.len());
    found
        .into_iter()
        .take(WORDS)
        .map(|name| Item {
            from: word.from,
            insert: format!("{} ", escaped(name)),
            label: name.clone(),
            about: "program".into(),
            kind: Kind::Word,
        })
        .collect()
}

/// The files and folders the word starts, in the folder it names: under
/// `folder` unless it's absolute or starts with `~/`. Where a command
/// goes, only folders and what can be run. Hidden ones show once the
/// word starts with a dot.
fn paths(word: &Word<'_>, folder: &Path, home: Option<&Path>) -> Vec<Item> {
    let (typed_folder, typed_name) = match word.typed.rfind('/') {
        Some(slash) => word.typed.split_at(slash + 1),
        None => ("", word.typed),
    };
    let named = unescaped(typed_folder);
    let wanted = unescaped(typed_name);
    let within = match (named.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => folder.join(&named),
    };
    let Ok(entries) = std::fs::read_dir(&within) else {
        return Vec::new();
    };
    let mut found: Vec<(String, bool)> = entries
        .flatten()
        .take(FOLDER_ENTRIES)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let fits = name.starts_with(&wanted)
                && (wanted.starts_with('.') || !name.starts_with('.'))
                && shows(&name);
            if !fits {
                return None;
            }
            let path = entry.path();
            let is_folder = path.is_dir();
            (is_folder || !word.command || runs(&path)).then_some((name, is_folder))
        })
        .collect();
    found.sort_unstable();
    found.truncate(WORDS);
    found
        .into_iter()
        .map(|(name, is_folder)| {
            let (end, about) = if is_folder {
                ("/", "folder")
            } else if word.command {
                (" ", "program")
            } else {
                (" ", "file")
            };
            Item {
                from: word.from,
                insert: format!("{typed_folder}{}{end}", escaped(&name)),
                label: format!("{name}{}", end.trim()),
                about: about.into(),
                kind: Kind::Word,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A project folder, a `$PATH` folder with two programs and a file
    /// that isn't one, and a history file.
    fn fixture() -> (tempfile::TempDir, Sources) {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        for folder in [
            "bin",
            "project/src",
            "project/.git",
            "project/my docs",
            "home/notes",
        ] {
            fs::create_dir_all(at.join(folder)).unwrap();
        }
        for file in [
            "bin/cargo",
            "bin/cat",
            "bin/readme",
            "project/Cargo.toml",
            "project/Cargo.lock",
            "project/run.sh",
            "project/.env",
            "project/src/lib.rs",
            "project/my docs/a b.txt",
            "project/bad\u{1b}[2Jname",
        ] {
            fs::write(at.join(file), "").unwrap();
        }
        for program in ["bin/cargo", "bin/cat", "project/run.sh"] {
            fs::set_permissions(at.join(program), fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(
            at.join("history"),
            ": 1700000000:0;cargo build\n\
             : 1700000001:0;git status\n\
             : 1700000002:0;cargo test --workspace\n\
             : 1700000003:0;echo one \\\ntwo\n\
             : 1700000004:0;cargo test --workspace\n\
             : 1700000005:0;cargo \u{1b}]0;x\u{7}fmt\n\
             plain bash line\n",
        )
        .unwrap();
        let sources = Sources::from(
            at.join("bin").as_os_str(),
            Some(&at.join("history")),
            Some(at.join("home")),
        );
        (dir, sources)
    }

    fn labels(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    /// The line after the first item of `kind` is filled in.
    fn filled(line: &str, items: &[Item], label: &str) -> String {
        let item = items.iter().find(|i| i.label == label).unwrap();
        format!("{}{}", &line[..item.from], item.insert)
    }

    #[test]
    fn the_first_word_completes_from_the_programs_on_path() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        let found = complete("ca", &project, &sources);
        assert_eq!(
            labels(&found),
            ["cargo test --workspace", "cargo build", "cat", "cargo"]
        );
        assert_eq!(filled("ca", &found, "cargo"), "cargo ");
        assert_eq!(
            labels(&complete("c", &project, &sources))[2..],
            ["cat", "cargo"],
            "the shortest name first"
        );
        assert!(
            complete("rea", &project, &sources).is_empty(),
            "a file on $PATH that can't be run isn't a program"
        );
        assert!(complete("", &project, &sources).is_empty(), "nothing typed");
        let after_a_pipe = complete("cat x | ca", &project, &sources);
        assert_eq!(labels(&after_a_pipe), ["cat", "cargo"]);
        assert_eq!(filled("cat x | ca", &after_a_pipe, "cat"), "cat x | cat ");
        assert_eq!(labels(&complete("sudo car", &project, &sources)), ["cargo"]);
    }

    #[test]
    fn later_words_complete_from_files_and_folders_where_it_runs() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        let found = complete("cat ", &project, &sources);
        assert_eq!(
            labels(&found),
            ["Cargo.lock", "Cargo.toml", "my docs/", "run.sh", "src/"],
            "hidden files and names with escapes in them aren't offered"
        );
        let found = complete("cat Cargo.t", &project, &sources);
        assert_eq!(
            filled("cat Cargo.t", &found, "Cargo.toml"),
            "cat Cargo.toml "
        );
        let found = complete("cat sr", &project, &sources);
        assert_eq!(
            filled("cat sr", &found, "src/"),
            "cat src/",
            "no space after a folder"
        );
        let found = complete("cat src/", &project, &sources);
        assert_eq!(filled("cat src/", &found, "lib.rs"), "cat src/lib.rs ");
        assert_eq!(
            labels(&complete("cat .", &project, &sources)),
            [".env", ".git/"]
        );
        let home = complete("ls ~/no", &project, &sources);
        assert_eq!(filled("ls ~/no", &home, "notes/"), "ls ~/notes/");
        let absolute = format!("ls {}/pro", dir.path().display());
        assert_eq!(
            labels(&complete(&absolute, &project, &sources)),
            ["project/"]
        );
        assert!(complete("cat nowhere/", &project, &sources).is_empty());
    }

    #[test]
    fn what_is_filled_in_is_escaped_for_the_shell() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        let found = complete("ls my", &project, &sources);
        assert_eq!(filled("ls my", &found, "my docs/"), "ls my\\ docs/");
        let inside = complete("ls my\\ docs/", &project, &sources);
        assert_eq!(
            filled("ls my\\ docs/", &inside, "a b.txt"),
            "ls my\\ docs/a\\ b.txt "
        );
        assert_eq!(escaped("a;rm -rf $HOME"), "a\\;rm\\ -rf\\ \\$HOME");
    }

    #[test]
    fn a_command_with_a_slash_completes_folders_and_what_can_be_run() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        let found = complete("./", &project, &sources);
        assert_eq!(labels(&found), ["my docs/", "run.sh", "src/"]);
        assert_eq!(filled("./", &found, "run.sh"), "./run.sh ");
    }

    #[test]
    fn nothing_is_guessed_inside_a_quote_a_variable_or_a_pattern() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        for line in ["cat 'Car", "cat \"Car", "cat $HO", "cat Car*", "echo `ca"] {
            let found = complete(line, &project, &sources);
            assert!(found.is_empty(), "{line}: {:?}", labels(&found));
        }
        assert_eq!(
            last_word("echo 'a b' Car"),
            Some(Word {
                from: 11,
                typed: "Car",
                command: false
            }),
            "a closed quote is over"
        );
    }

    #[test]
    fn history_offers_whole_commands_newest_first_and_can_be_turned_off() {
        let (dir, sources) = fixture();
        let project = dir.path().join("project");
        assert_eq!(
            sources.history,
            [
                "plain bash line",
                "cargo test --workspace",
                "git status",
                "cargo build"
            ],
            "each once, newest first; none over two lines or with escapes"
        );
        let found = complete(" git", &project, &sources);
        assert_eq!(labels(&found), ["git status"]);
        assert_eq!(found[0].kind, Kind::History);
        assert_eq!(filled(" git", &found, "git status"), " git status");
        assert!(
            history("git status", &sources).is_empty(),
            "what you've typed in full isn't offered again"
        );
        let home = Some(Path::new("/Users/me"));
        let env = |by_forge: Option<&str>, by_shell: Option<&str>, shell: Option<&str>| {
            let named = HistoryNamed {
                by_forge: by_forge.map(OsString::from),
                by_shell: by_shell.map(OsString::from),
                shell: shell.map(OsString::from),
            };
            history_file(&named, home)
        };
        let zsh = Some("/bin/zsh");
        assert_eq!(env(Some(""), Some("/h"), zsh), None, "empty turns it off");
        assert_eq!(env(Some("/mine"), Some("/h"), zsh), Some("/mine".into()));
        assert_eq!(env(None, Some("/h"), zsh), Some("/h".into()));
        assert_eq!(env(None, None, zsh), Some("/Users/me/.zsh_history".into()));
        assert_eq!(
            env(None, Some(""), Some("/opt/homebrew/bin/bash")),
            Some("/Users/me/.bash_history".into())
        );
        assert_eq!(env(None, None, Some("/usr/local/bin/fish")), None);
        assert_eq!(env(None, None, None), None);
        let none = Sources::from(dir.path().join("bin").as_os_str(), None, None);
        assert_eq!(labels(&complete("ca", &project, &none)), ["cat", "cargo"]);
        let missing = Sources::from(OsStr::new(""), Some(&dir.path().join("nope")), None);
        assert!(missing.history.is_empty() && missing.programs.is_empty());
    }

    #[test]
    fn a_long_history_file_is_read_from_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history");
        let lines: Vec<String> = (0..40_000)
            .map(|n| format!(": 1700000000:0;echo line number {n}"))
            .collect();
        let text = lines.join("\n") + "\n";
        fs::write(&path, &text).unwrap();
        let commands = read_history(&path);
        assert_eq!(commands[0], "echo line number 39999");
        assert_eq!(commands.len(), HISTORY_KEPT);
        assert!(commands.iter().all(|c| c.starts_with("echo line number ")));
    }
}
