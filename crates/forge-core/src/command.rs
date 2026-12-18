//! The strict shell subset that bots' commands are written in (spec §8.2).
//!
//! Forge never hands a command string to `sh -c`. A command line is parsed
//! into separate commands joined by `|`, `&&`, `||` or `;`, each with its own
//! words and redirects. Every command is checked against the permission rules
//! on its own, and the runner executes the argv directly.
//!
//! Anything a shell would expand is refused rather than passed through
//! silently: variables, command substitution, subshells, globs, `~`, brace
//! expansion, background jobs, here-documents and comments.
//!
//! A command that needs a variable is written `env NAME=value command`, and
//! Forge reads it as `env` would: it sets the variables and starts the
//! command itself, which every check is about ([`Segment::command`]). Any
//! other way of starting a program through `env` is refused, so what Forge
//! checks is what runs.

use crate::redact::{MARK, Redactor};
use std::borrow::Cow;
use std::fmt;

/// A parsed command line: one or more commands joined by operators.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandLine {
    pub segments: Vec<Segment>,
}

/// One command: its words, its redirects, and how it connects to the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Segment {
    /// Its words as written, as it's shown: `env A=1 cargo test` has four.
    /// What it runs is [`Segment::command`].
    pub words: Vec<String>,
    pub redirects: Vec<Redirect>,
    /// The operator after this command; `None` for the last one.
    pub then: Option<Op>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `|`
    Pipe,
    /// `&&`
    And,
    /// `||`
    Or,
    /// `;`
    Seq,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    pub kind: RedirectKind,
    /// The file name; empty for `2>&1`.
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectKind {
    /// `< file`
    In,
    /// `> file`
    Out,
    /// `>> file`
    Append,
    /// `2> file`
    Err,
    /// `2>> file`
    ErrAppend,
    /// `2>&1`
    ErrToOut,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("the command is empty")]
    Empty,
    #[error("{what} isn't supported (at character {at}); Forge runs commands without a shell")]
    Unsupported { what: &'static str, at: usize },
    #[error("a quote that starts at character {at} is never closed")]
    UnterminatedQuote { at: usize },
    #[error("`{op}` at character {at} needs a command on both sides")]
    MissingCommand { op: Op, at: usize },
    #[error("the redirect at character {at} needs a file name")]
    MissingRedirectTarget { at: usize },
    #[error("{0}")]
    Env(#[from] EnvRefusal),
}

/// Why a command `env` starts isn't run: Forge reads `env` only as `env`
/// alone or `env NAME=value command`, and starts the command itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvRefusal {
    #[error("`env` is read by its name only; write `env NAME=value command`")]
    ByPath,
    #[error("`env`'s options aren't read; write `env NAME=value command`")]
    Option,
    #[error(
        "`env` takes each word with a `=` before the command for a variable, and a variable's \
         name is letters, digits and `_`, not starting with a digit; write `./` before a \
         program whose path has a `=`"
    )]
    Name,
    #[error("`env` can't set a `GIT_` variable: Forge gives git its settings through them")]
    GitSettings,
    #[error("`env` can't set `PATH`: it decides which program runs")]
    Path,
    #[error("`env` can't set `CI`: Forge sets it")]
    Ci,
    #[error("`env` needs a variable and a command: `env NAME=value command`")]
    Unused,
    #[error("one `env` is enough")]
    Twice,
    #[error("`env` can't set variables for git: git runs with Forge's settings alone")]
    ForGit,
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Op::Pipe => "|",
            Op::And => "&&",
            Op::Or => "||",
            Op::Seq => ";",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Word(String),
    Op(Op),
    Redir(RedirectKind),
}

/// Parse a command line written in Forge's shell subset.
pub fn parse(input: &str) -> Result<CommandLine, ParseError> {
    let toks = tokenize(input)?;
    let mut segments: Vec<Segment> = Vec::new();
    let mut cur = Segment::default();
    let mut iter = toks.into_iter().peekable();

    while let Some((tok, at)) = iter.next() {
        match tok {
            Tok::Word(w) => cur.words.push(w),
            Tok::Redir(RedirectKind::ErrToOut) => cur.redirects.push(Redirect {
                kind: RedirectKind::ErrToOut,
                target: String::new(),
            }),
            Tok::Redir(kind) => match iter.next() {
                Some((Tok::Word(target), _)) => cur.redirects.push(Redirect { kind, target }),
                _ => return Err(ParseError::MissingRedirectTarget { at }),
            },
            Tok::Op(op) => {
                if cur.words.is_empty() {
                    return Err(ParseError::MissingCommand { op, at });
                }
                cur.then = Some(op);
                segments.push(std::mem::take(&mut cur));
            }
        }
    }

    if !cur.words.is_empty() {
        segments.push(cur);
    } else if !cur.redirects.is_empty() {
        return Err(ParseError::MissingRedirectTarget {
            at: input.chars().count(),
        });
    } else {
        match segments.last_mut() {
            None => return Err(ParseError::Empty),
            // A trailing `;` is harmless: `cargo test;`
            Some(last) if last.then == Some(Op::Seq) => last.then = None,
            Some(last) => {
                let op = last.then.unwrap_or(Op::Seq);
                return Err(ParseError::MissingCommand {
                    op,
                    at: input.chars().count(),
                });
            }
        }
    }

    for seg in &segments {
        check_env(&seg.words)?;
    }
    Ok(CommandLine { segments })
}

/// Whether `word` names `env`: in any case, as a Mac's disk compares names.
fn is_env(word: &str) -> bool {
    program_name(word).eq_ignore_ascii_case("env")
}

/// Check how a command uses `env`: alone, or as `env NAME=value command`,
/// with at least one variable, each named as a shell names one, none that
/// Forge sets itself or that decides which program runs, and a command
/// after them that isn't `env` again or git.
fn check_env(words: &[String]) -> Result<(), EnvRefusal> {
    let Some((first, rest)) = words.split_first() else {
        return Ok(());
    };
    if !is_env(first) {
        return Ok(());
    }
    if first.contains('/') {
        return Err(EnvRefusal::ByPath);
    }
    if rest.is_empty() {
        // `env` alone shows the environment.
        return Ok(());
    }
    let mut set = 0;
    for word in rest {
        // An option comes before the command, so this is one.
        if word.starts_with('-') {
            return Err(EnvRefusal::Option);
        }
        let Some((name, _value)) = word.split_once('=') else {
            break;
        };
        check_name(name)?;
        set += 1;
    }
    let command = &rest[set..];
    match command.first() {
        None => Err(EnvRefusal::Unused),
        Some(_) if set == 0 => Err(EnvRefusal::Unused),
        Some(program) if is_env(program) => Err(EnvRefusal::Twice),
        Some(_) if crate::git::is_git(command) => Err(EnvRefusal::ForGit),
        Some(_) => Ok(()),
    }
}

/// Check the name of a variable `env` would set.
fn check_name(name: &str) -> Result<(), EnvRefusal> {
    let mut chars = name.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !first || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(EnvRefusal::Name);
    }
    match name {
        "PATH" => Err(EnvRefusal::Path),
        "CI" => Err(EnvRefusal::Ci),
        _ if name.starts_with("GIT_") => Err(EnvRefusal::GitSettings),
        _ => Ok(()),
    }
}

/// Where the program is among the words of a command [`parse`] read: after
/// `env` and the variables it sets, else first.
pub fn program_at(words: &[String]) -> usize {
    let Some((first, rest)) = words.split_first() else {
        return 0;
    };
    let set = rest.iter().take_while(|word| word.contains('=')).count();
    if is_env(first) && set > 0 && set < rest.len() {
        1 + set
    } else {
        0
    }
}

fn tokenize(input: &str) -> Result<Vec<(Tok, usize)>, ParseError> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            ' ' | '\t' => i += 1,
            '\n' | '\r' => {
                return Err(ParseError::Unsupported {
                    what: "a line break",
                    at: i,
                });
            }
            _ => {
                let (tok, next) = if let Some((tok, len)) = symbol(&chars, i)? {
                    (tok, i + len)
                } else {
                    let (word, next) = read_word(&chars, i)?;
                    (Tok::Word(word), next)
                };
                toks.push((tok, i));
                i = next;
            }
        }
    }
    Ok(toks)
}

/// An operator or redirect starting at `i`, with its length in characters.
fn symbol(chars: &[char], i: usize) -> Result<Option<(Tok, usize)>, ParseError> {
    let unsupported = |what| Err(ParseError::Unsupported { what, at: i });
    let next = chars.get(i + 1).copied();
    let after = chars.get(i + 2).copied();
    let found = match (chars[i], next) {
        ('|', Some('|')) => (Tok::Op(Op::Or), 2),
        ('|', Some('&')) => return unsupported("`|&`"),
        ('|', _) => (Tok::Op(Op::Pipe), 1),
        ('&', Some('&')) => (Tok::Op(Op::And), 2),
        ('&', _) => return unsupported("running in the background (`&`)"),
        (';', Some(';')) => return unsupported("`;;`"),
        (';', _) => (Tok::Op(Op::Seq), 1),
        ('<', Some('<')) => return unsupported("a here-document (`<<`)"),
        ('<', _) => (Tok::Redir(RedirectKind::In), 1),
        ('>', Some('>')) => (Tok::Redir(RedirectKind::Append), 2),
        ('>', Some('|' | '&')) => return unsupported("this kind of redirect"),
        ('>', _) => (Tok::Redir(RedirectKind::Out), 1),
        // `2>`, `2>>` and `2>&1`, only where the `2` starts a word.
        ('2', Some('>')) => match (after, chars.get(i + 3).copied()) {
            (Some('>'), _) => (Tok::Redir(RedirectKind::ErrAppend), 3),
            (Some('&'), Some('1')) => (Tok::Redir(RedirectKind::ErrToOut), 4),
            (Some('&'), _) => return unsupported("this kind of redirect"),
            _ => (Tok::Redir(RedirectKind::Err), 2),
        },
        _ => return Ok(None),
    };
    Ok(Some(found))
}

/// Read one word starting at `i`; returns the word and the index after it.
fn read_word(chars: &[char], mut i: usize) -> Result<(String, usize), ParseError> {
    let start = i;
    let mut word = String::new();
    while let Some(&c) = chars.get(i) {
        match c {
            ' ' | '\t' | '\n' | '\r' | '|' | '&' | ';' | '<' | '>' => break,
            '\'' => i = read_single_quoted(chars, i, &mut word)?,
            '"' => i = read_double_quoted(chars, i, &mut word)?,
            '\\' => match chars.get(i + 1) {
                Some('\n') | None => {
                    return Err(ParseError::Unsupported {
                        what: "a trailing backslash",
                        at: i,
                    });
                }
                Some(&escaped) => {
                    word.push(escaped);
                    i += 2;
                }
            },
            _ => {
                if let Some(what) = expansion(c, i == start) {
                    return Err(ParseError::Unsupported { what, at: i });
                }
                word.push(c);
                i += 1;
            }
        }
    }
    Ok((word, i))
}

/// Why `c` can't appear unquoted, if it can't. `first` is true at the start
/// of a word, where `~` and `#` mean something to a shell.
fn expansion(c: char, first: bool) -> Option<&'static str> {
    Some(match c {
        '$' => "variables and expansions (`$`)",
        '`' => "command substitution (backticks)",
        '(' | ')' => "subshells and grouping",
        '{' | '}' => "brace expansion; quote it",
        '*' | '?' | '[' => {
            "globs (`*`, `?`, `[`), which aren't expanded; quote them or list the files"
        }
        '~' if first => "`~`; write the full path",
        '#' if first => "comments (`#`)",
        _ => return None,
    })
}

/// `'...'`: everything is literal. Returns the index after the closing quote.
fn read_single_quoted(chars: &[char], open: usize, word: &mut String) -> Result<usize, ParseError> {
    let close = chars[open + 1..]
        .iter()
        .position(|&c| c == '\'')
        .ok_or(ParseError::UnterminatedQuote { at: open })?;
    word.extend(&chars[open + 1..open + 1 + close]);
    Ok(open + close + 2)
}

/// `"..."`: literal except a backslash before `"`, `\\`, `$` or a backtick;
/// an unescaped `$` or backtick is refused. Returns the index after the closing quote.
fn read_double_quoted(chars: &[char], open: usize, word: &mut String) -> Result<usize, ParseError> {
    let mut i = open + 1;
    loop {
        match chars.get(i) {
            None => return Err(ParseError::UnterminatedQuote { at: open }),
            Some('"') => return Ok(i + 1),
            Some('\\') if matches!(chars.get(i + 1), Some('"' | '\\' | '$' | '`')) => {
                word.push(chars[i + 1]);
                i += 2;
            }
            Some('$') => {
                return Err(ParseError::Unsupported {
                    what: "expansion inside double quotes (`$`)",
                    at: i,
                });
            }
            Some('`') => {
                return Err(ParseError::Unsupported {
                    what: "command substitution (backticks)",
                    at: i,
                });
            }
            Some(&c) => {
                word.push(c);
                i += 1;
            }
        }
    }
}

/// A word as the parser reads it back: bare if it can be, else quoted.
pub(crate) fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%^…".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// A word without its secrets, as [`quote`] writes it. The mark of a secret
/// needs no quotes; the same letters written by a bot have them.
fn quote_clear(clear: Cow<'_, str>) -> String {
    match clear {
        Cow::Borrowed(word) => quote(word),
        Cow::Owned(word) => {
            let around = word.replace(MARK, "");
            if quote(&around) == around || around.is_empty() {
                word
            } else {
                format!("'{}'", word.replace('\'', r"'\''"))
            }
        }
    }
}

/// The words of a command, each without `secrets`; one with none is
/// borrowed.
///
/// What hides one word hides nothing else of the line. What would run, the
/// program and `env` before it, is never hidden, nor a part of what hides a
/// word after it: a value in a project's `.env` may be a program's name, or
/// be made to be one. A secret that starts before the program and goes on
/// into it would be told by it, so such a command isn't run
/// ([`hides_program`]), and none of it is shown.
pub fn clear_words<'w>(words: &'w [String], secrets: &Redactor) -> Vec<Cow<'w, str>> {
    let Some(first) = words.first() else {
        return Vec::new();
    };
    if sets_variable(first) || hides_program(words, secrets) {
        // No program's name to show: such a command isn't run.
        return secrets.words(words);
    }
    let at = program_at(words);
    let mut clear = vec![Cow::Borrowed(first.as_str())];
    if at > 0 {
        clear.extend(secrets.words(&words[1..at]));
        clear.push(Cow::Borrowed(words[at].as_str()));
    }
    clear.extend(secrets.words(&words[at + 1..]));
    clear
}

/// Whether a secret starts before a command's program and goes on into it.
///
/// The program's name is always shown, so it would tell a part of it:
/// `env PASS=correct horse battery ./login` runs `horse`.
pub fn hides_program(words: &[String], secrets: &Redactor) -> bool {
    let at = program_at(words);
    let within = |clear: &[Cow<'_, str>]| matches!(clear.first(), Some(Cow::Owned(_)));
    at > 0 && within(&secrets.words(words)[at..]) && !within(&secrets.words(&words[at..]))
}

/// Whether `word` reads as a variable being set, `NAME=value`: before a
/// command a shell takes it so, and Forge, which has none, would take it
/// for a program. One with a `/` before the `=` is a path.
pub fn sets_variable(word: &str) -> bool {
    word.split_once('=')
        .is_some_and(|(name, _)| !name.contains('/'))
}

/// A program word's file name: `rm` for `/bin/rm`.
pub fn program_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// A command as it's shown: each word of it as [`clear_words`] has it.
pub fn shown_words(argv: &[String], secrets: &Redactor) -> String {
    let words = clear_words(argv, secrets).into_iter().map(quote_clear);
    words.collect::<Vec<_>>().join(" ")
}

impl Segment {
    /// What it runs: the program and its arguments. For `env NAME=value
    /// command`, the command, which Forge starts itself with the variables
    /// set ([`Segment::variables`]); every check is about it.
    pub fn command(&self) -> &[String] {
        &self.words[program_at(&self.words)..]
    }

    /// The variables `env NAME=value command` sets for its command, each
    /// name with its value; none for any other.
    pub fn variables(&self) -> impl Iterator<Item = (&str, &str)> {
        let set = self
            .words
            .get(1..program_at(&self.words))
            .unwrap_or_default();
        set.iter().filter_map(|word| word.split_once('='))
    }

    /// Whether it sets a variable for its command: a variable can change
    /// what any program does, so no rule allows it.
    pub fn sets_variables(&self) -> bool {
        program_at(&self.words) > 0
    }

    /// The command as text, with its words written out as `words`, and each
    /// file of a redirect by `file`.
    fn text(&self, words: &str, file: impl Fn(&str) -> String) -> String {
        let redirects = self.redirects.iter().map(|r| match r.kind {
            RedirectKind::In => format!(" < {}", file(&r.target)),
            RedirectKind::Out => format!(" > {}", file(&r.target)),
            RedirectKind::Append => format!(" >> {}", file(&r.target)),
            RedirectKind::Err => format!(" 2> {}", file(&r.target)),
            RedirectKind::ErrAppend => format!(" 2>> {}", file(&r.target)),
            RedirectKind::ErrToOut => " 2>&1".into(),
        });
        std::iter::once(words.to_string())
            .chain(redirects)
            .collect()
    }
}

impl CommandLine {
    /// The line as it's shown: every command and operator of it, each word
    /// without `secrets` (see [`shown_words`]), and the name of each file it
    /// reads or writes by a redirect (see [`Redactor::name`]).
    pub fn shown(&self, secrets: &Redactor) -> String {
        self.text(|seg| {
            let words = shown_words(&seg.words, secrets);
            seg.text(&words, |file| quote_clear(secrets.name(file)))
        })
    }

    /// The line as text, with each command of it by `command`.
    fn text(&self, command: impl Fn(&Segment) -> String) -> String {
        let commands = self.segments.iter().map(|seg| match seg.then {
            Some(op) => format!("{} {op}", command(seg)),
            None => command(seg),
        });
        commands.collect::<Vec<_>>().join(" ")
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words: Vec<String> = self.words.iter().map(|w| quote(w)).collect();
        f.write_str(&self.text(&words.join(" "), quote))
    }
}

impl fmt::Display for CommandLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(ToString::to_string))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argvs(line: &CommandLine) -> Vec<Vec<&str>> {
        line.segments
            .iter()
            .map(|s| s.words.iter().map(String::as_str).collect())
            .collect()
    }

    #[test]
    fn simple_command() {
        let line = parse("cargo test --test orders").unwrap();
        assert_eq!(
            argvs(&line),
            vec![vec!["cargo", "test", "--test", "orders"]]
        );
        assert_eq!(line.segments[0].then, None);
    }

    #[test]
    fn quotes_and_escapes() {
        let line = parse(r#"git commit -m "fix: don't crash" 'a b' c\ d"#).unwrap();
        assert_eq!(
            argvs(&line),
            vec![vec![
                "git",
                "commit",
                "-m",
                "fix: don't crash",
                "a b",
                "c d"
            ]]
        );
        let line = parse(r#"echo "say \"hi\"" '$HOME' "a\$b""#).unwrap();
        assert_eq!(
            argvs(&line),
            vec![vec!["echo", "say \"hi\"", "$HOME", "a$b"]]
        );
        let line = parse("echo '' \"\"").unwrap();
        assert_eq!(argvs(&line), vec![vec!["echo", "", ""]]);
    }

    #[test]
    fn operators_split_commands() {
        let line = parse("npm test && rm -rf x").unwrap();
        assert_eq!(
            argvs(&line),
            vec![vec!["npm", "test"], vec!["rm", "-rf", "x"]]
        );
        assert_eq!(line.segments[0].then, Some(Op::And));

        let line = parse("git log --oneline | head -3 ; echo done || true").unwrap();
        assert_eq!(line.segments.len(), 4);
        let ops: Vec<_> = line.segments.iter().map(|s| s.then).collect();
        assert_eq!(ops, vec![Some(Op::Pipe), Some(Op::Seq), Some(Op::Or), None]);
    }

    #[test]
    fn redirects() {
        let line = parse("cargo test 2>&1 > out.txt 2>> err.log < in.txt").unwrap();
        let kinds: Vec<_> = line.segments[0].redirects.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            vec![
                RedirectKind::ErrToOut,
                RedirectKind::Out,
                RedirectKind::ErrAppend,
                RedirectKind::In
            ]
        );
        assert_eq!(line.segments[0].redirects[1].target, "out.txt");
        assert_eq!(argvs(&line), vec![vec!["cargo", "test"]]);
    }

    #[test]
    fn trailing_semicolon_is_fine() {
        let line = parse("cargo test;").unwrap();
        assert_eq!(line.segments.len(), 1);
        assert_eq!(line.segments[0].then, None);
    }

    #[test]
    fn refuses_shell_features() {
        for bad in [
            "echo $HOME",
            "echo ${HOME}",
            "echo \"$HOME\"",
            "echo `whoami`",
            "echo $(whoami)",
            "(cd x && make)",
            "sleep 10 &",
            "rm -rf *",
            "ls src/*.rs",
            "cat ~/.ssh/id_rsa",
            "echo {a,b}",
            "cat <<EOF",
            "echo hi # comment",
            "echo a\necho b",
            "cmd |& tee x",
            "cmd >| x",
        ] {
            assert!(
                matches!(parse(bad), Err(ParseError::Unsupported { .. })),
                "should refuse: {bad:?} → {:?}",
                parse(bad)
            );
        }
    }

    #[test]
    fn reports_malformed_input() {
        assert_eq!(parse(""), Err(ParseError::Empty));
        assert_eq!(parse("   "), Err(ParseError::Empty));
        assert!(matches!(
            parse("echo 'oops"),
            Err(ParseError::UnterminatedQuote { .. })
        ));
        assert!(matches!(
            parse("&& ls"),
            Err(ParseError::MissingCommand { .. })
        ));
        assert!(matches!(
            parse("ls &&"),
            Err(ParseError::MissingCommand { .. })
        ));
        assert!(matches!(
            parse("ls | | wc"),
            Err(ParseError::MissingCommand { .. })
        ));
        assert!(matches!(
            parse("ls >"),
            Err(ParseError::MissingRedirectTarget { .. })
        ));
        assert!(matches!(
            parse("> out.txt"),
            Err(ParseError::MissingRedirectTarget { .. })
        ));
    }

    /// What's hidden of a line is a word of a command, never a command, an
    /// operator or a program's name, and it's hidden however it's quoted.
    #[test]
    fn a_shown_line_hides_secrets_and_no_command() {
        let secrets = Redactor::new(
            [
                "; touch pwned",
                "touch pwned",
                "touch built now",
                "./deploy.sh",
                "it's-a-pass-123",
                "correct horse battery",
            ]
            .map(String::from),
        );
        for (line, shown) in [
            ("echo hi ; touch pwned", "echo hi ; touch pwned"),
            ("touch built now", "touch built now"),
            ("./deploy.sh > ./deploy.sh", "./deploy.sh > [redacted]"),
            ("sh ./deploy.sh && ls", "sh [redacted] && ls"),
            ("./login \"it's-a-pass-123\"", "./login [redacted]"),
            ("./login \"-p it's-a-pass-123\"", "./login '-p [redacted]'"),
            ("./login -p=\"it's-a-pass-123\"", "./login -p=[redacted]"),
            (
                "PASS=\"it's-a-pass-123\" ./login",
                "PASS=[redacted] ./login",
            ),
            ("./a=./deploy.sh x", "./a=./deploy.sh x"),
            (
                "PASS=correct horse battery ./login",
                "[redacted] [redacted] [redacted] ./login",
            ),
            (
                "./login correct horse battery | cat",
                "./login [redacted] [redacted] [redacted] | cat",
            ),
            // What `env` starts is a program too.
            (
                "env A=1 ./deploy.sh ./deploy.sh",
                "env A=1 ./deploy.sh [redacted]",
            ),
            (
                "env A=1 \"B=it's-a-pass-123\" ./deploy.sh",
                "env A=1 B=[redacted] ./deploy.sh",
            ),
            (
                "env A=./deploy.sh ./deploy.sh",
                "env A=[redacted] ./deploy.sh",
            ),
            // The same letters, written by a bot, are no mark.
            ("echo '[redacted]'", "echo '[redacted]'"),
            ("echo 'a b' 2>&1", "echo 'a b' 2>&1"),
        ] {
            assert_eq!(parse(line).unwrap().shown(&secrets), shown, "{line}");
        }
    }

    /// `env NAME=value command` runs the command with the variables set;
    /// every other way of starting a program through `env` is refused.
    #[test]
    fn env_sets_variables_for_the_command_it_starts() {
        let line = parse("env RUST_LOG=debug 'A=a b' cargo test | env").unwrap();
        let (seg, alone) = (&line.segments[0], &line.segments[1]);
        assert_eq!(seg.command(), ["cargo", "test"]);
        let set: Vec<(&str, &str)> = seg.variables().collect();
        assert_eq!(set, [("RUST_LOG", "debug"), ("A", "a b")]);
        assert!(seg.sets_variables());
        assert_eq!(seg.words.len(), 5, "shown as written");
        // `env` alone shows the environment.
        assert_eq!(alone.command(), ["env"]);
        assert!(!alone.sets_variables() && alone.variables().next().is_none());
        assert_eq!(parse("ENV A=1 ./x").unwrap().segments[0].command(), ["./x"]);

        for (line, why) in [
            ("/usr/bin/env A=1 ./x", EnvRefusal::ByPath),
            ("./env A=1 ./x", EnvRefusal::ByPath),
            ("/usr/bin/env", EnvRefusal::ByPath),
            ("env -i A=1 ./x", EnvRefusal::Option),
            ("env A=1 -u B ./x", EnvRefusal::Option),
            ("env -S'./x y'", EnvRefusal::Option),
            ("env -- ./x", EnvRefusal::Option),
            ("env - ./x", EnvRefusal::Option),
            ("env ./check.sh=1 ./x", EnvRefusal::Name),
            ("env 1A=1 ./x", EnvRefusal::Name),
            ("env =1 ./x", EnvRefusal::Name),
            ("env A-B=1 ./x", EnvRefusal::Name),
            ("env GIT_DIR=x ./x", EnvRefusal::GitSettings),
            ("env GIT_CONFIG_COUNT=0 cargo test", EnvRefusal::GitSettings),
            ("env PATH=./bin cargo test", EnvRefusal::Path),
            ("env CI=0 cargo test", EnvRefusal::Ci),
            ("env ./x", EnvRefusal::Unused),
            ("env cargo test", EnvRefusal::Unused),
            ("env A=1", EnvRefusal::Unused),
            ("ls && env A=1", EnvRefusal::Unused),
            ("env A=1 env ./x", EnvRefusal::Twice),
            ("env A=1 /usr/bin/ENV ./x", EnvRefusal::Twice),
            ("env HOME=. git status", EnvRefusal::ForGit),
            ("env A=1 /usr/bin/Git status", EnvRefusal::ForGit),
            ("env A=1 git-commit -m x", EnvRefusal::ForGit),
        ] {
            assert_eq!(parse(line), Err(ParseError::Env(why)), "{line}");
        }
        // Lowercase names are other variables: git reads `GIT_DIR` only.
        parse("env git_dir=x path=y ci=1 ./x").expect("other variables");
    }

    /// A secret that starts before a program and goes on into it would be
    /// told by the program's name, which is always shown.
    #[test]
    fn a_program_inside_a_secret_is_found() {
        let secrets =
            Redactor::new(["correct horse battery", "./deploy.sh --prod"].map(String::from));
        let words = |line: &str| parse(line).unwrap().segments.remove(0).words;
        for line in [
            "env PASS=correct horse battery ./login",
            "env A=1 PASS=correct horse battery",
        ] {
            assert!(hides_program(&words(line), &secrets), "{line}");
        }
        for line in [
            "env PASS='correct horse battery' ./login",
            "env A=1 ./deploy.sh --prod",
            "./deploy.sh --prod",
            "./login correct horse battery",
            "correct horse battery",
        ] {
            assert!(!hides_program(&words(line), &secrets), "{line}");
        }
        // One that starts at the program hides nothing after it, as for a
        // program alone.
        let shown = parse("env A=1 ./deploy.sh --prod").unwrap().shown(&secrets);
        assert_eq!(shown, "env A=1 ./deploy.sh --prod");
        let refused = parse("env PASS=correct horse battery ./login").unwrap();
        assert_eq!(
            refused.shown(&secrets),
            "env [redacted] [redacted] [redacted] ./login"
        );
    }

    #[test]
    fn display_round_trips() {
        for input in [
            "cargo test",
            "git commit -m 'fix it' && git push",
            "cargo test 2>&1 | tail -n 5",
            "env A=1 'B=x y' cargo test",
        ] {
            let line = parse(input).unwrap();
            assert_eq!(parse(&line.to_string()).unwrap(), line, "{input}");
        }
    }
}
