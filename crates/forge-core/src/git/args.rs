//! Reading a git command's arguments.

/// The words of `sub`'s arguments that aren't options or option values.
pub(super) fn positionals<'a>(sub: &str, args: &[&'a str]) -> Vec<&'a str> {
    // Options whose value is the next word.
    let takes_value: &[&str] = match sub {
        "push" => &["-o", "--push-option", "--repo"],
        "branch" => &["-u", "--set-upstream-to"],
        "stash" => &["-m", "--message"],
        _ => &[],
    };
    let mut out = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if *word == "--" {
            out.extend(words.copied());
            break;
        }
        if takes_value.contains(word) {
            words.next();
        } else if !word.starts_with('-') {
            out.push(*word);
        }
    }
    out
}

/// Whether a short flag is set, alone (`-f`) or in a cluster (`-fd`). A
/// short option with its value attached (`-ofoo`) can read as a flag: for
/// a refusal that refuses too much, never too little, and for the safety
/// net it only saves a snapshot too many.
pub(super) fn has_short(args: &[&str], flag: char) -> bool {
    args.iter().any(|a| is_short_flag(a, flag))
}

/// Whether a long option is given, with or without `=value`, or as any
/// abbreviation of it: git takes `--upload` for `--upload-pack` when no
/// other option of the command starts so.
pub(super) fn has_long(args: &[&str], option: &str) -> bool {
    args.iter().any(|a| {
        let name = a.split('=').next().unwrap_or(a);
        name.len() > 2 && name.starts_with("--") && option.starts_with(name)
    })
}

/// `-f`, or a cluster of short flags containing it like `-fd`.
pub(super) fn is_short_flag(arg: &str, flag: char) -> bool {
    arg.strip_prefix('-')
        .is_some_and(|rest| !rest.starts_with('-') && rest.contains(flag))
}
