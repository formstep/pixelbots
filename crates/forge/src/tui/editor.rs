//! Your editor, for a text you change before forged takes it: a skill
//! change's text (spec §5.2). It runs on your terminal, which the TUI sets
//! aside meanwhile, on a temporary file only you can read; what you save
//! goes to forged, which checks it as it checked the bot's.

use std::io;
use std::process::Command;

/// The editor you use: `$VISUAL`, else `$EDITOR`, else `vi`.
pub fn yours() -> String {
    ["VISUAL", "EDITOR"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|e| e.to_string_lossy().trim().to_string())
        .find(|e| !e.is_empty())
        .unwrap_or_else(|| "vi".into())
}

/// Open `text` in `editor` (a command line, as `$EDITOR` says it, run by
/// `/bin/sh` with the file's path after it) and give back what you saved;
/// `None` if you saved it as it was. An editor that fails changes nothing.
/// Blocking: it waits until you're done.
pub fn edit_with(editor: &str, text: &str, suffix: &str) -> io::Result<Option<String>> {
    let file = tempfile::Builder::new()
        .prefix("forge-")
        .suffix(suffix)
        .tempfile()?;
    std::fs::write(file.path(), text)?;
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("forge-editor")
        .arg(file.path())
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "`{editor}` ended with {status}; nothing changed"
        )));
    }
    let saved = std::fs::read_to_string(file.path())?;
    Ok((saved != text).then_some(saved))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_you_save_comes_back_and_nothing_if_you_change_nothing() {
        let saved = edit_with("sed -i '' -e 's/one/two/'", "one\nthree\n", ".md").unwrap();
        assert_eq!(saved.as_deref(), Some("two\nthree\n"));
        assert_eq!(edit_with("true", "one\n", ".md").unwrap(), None);
        let failed = edit_with("false", "one\n", ".md").unwrap_err();
        assert!(failed.to_string().contains("nothing changed"), "{failed}");
    }

    #[test]
    fn the_file_is_yours_alone_and_named_for_what_it_holds() {
        let seen = edit_with(
            "sh -c 'stat -f %Lp \"$0\" > \"$0.mode\"; basename \"$0\" > \"$0.name\"; \
             cat \"$0.mode\" \"$0.name\" > \"$0\"; rm \"$0.mode\" \"$0.name\"'",
            "x",
            ".md",
        )
        .unwrap()
        .unwrap();
        let mut lines = seen.lines();
        assert_eq!(lines.next(), Some("600"));
        let name = lines.next().unwrap();
        assert!(
            name.starts_with("forge-")
                && std::path::Path::new(name)
                    .extension()
                    .is_some_and(|e| e == "md"),
            "{name}"
        );
    }
}
