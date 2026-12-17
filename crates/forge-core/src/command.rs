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
    pub argv: Vec<String>,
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
            Tok::Word(w) => cur.argv.push(w),
            Tok::Redir(RedirectKind::ErrToOut) => cur.redirects.push(Redirect {
                kind: RedirectKind::ErrToOut,
                target: String::new(),
            }),
            Tok::Redir(kind) => match iter.next() {
                Some((Tok::Word(target), _)) => cur.redirects.push(Redirect { kind, target }),
                _ => return Err(ParseError::MissingRedirectTarget { at }),
            },
            Tok::Op(op) => {
                if cur.argv.is_empty() {
                    return Err(ParseError::MissingCommand { op, at });
                }
                cur.then = Some(op);
                segments.push(std::mem::take(&mut cur));
            }
        }
    }

    if !cur.argv.is_empty() {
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

    Ok(CommandLine { segments })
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
/// What hides one word hides nothing else of the line. What would run is
/// never hidden, nor a part of what hides a word after it: a value in a
/// project's `.env` may be a program's name, or be made to be one. The
/// program `env` starts is one too.
pub fn clear_words<'w>(argv: &'w [String], secrets: &Redactor) -> Vec<Cow<'w, str>> {
    let Some((program, arguments)) = argv.split_first() else {
        return Vec::new();
    };
    if sets_variable(program) {
        // No program's name: such a command isn't run.
        return secrets.words(argv);
    }
    let mut clear = vec![Cow::Borrowed(program.as_str())];
    clear.extend(secrets.words(arguments));
    let starts = |word: &String| !sets_variable(word) && !word.starts_with('-');
    if program_name(program) == "env"
        && let Some(at) = argv[1..].iter().position(starts)
    {
        clear[at + 1] = Cow::Borrowed(argv[at + 1].as_str());
    }
    clear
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
            let words = shown_words(&seg.argv, secrets);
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
        let words: Vec<String> = self.argv.iter().map(|w| quote(w)).collect();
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
            .map(|s| s.argv.iter().map(String::as_str).collect())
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
            ("env ./deploy.sh ./deploy.sh", "env ./deploy.sh [redacted]"),
            (
                "/usr/bin/env A=1 \"B=it's-a-pass-123\" ./deploy.sh",
                "/usr/bin/env A=1 B=[redacted] ./deploy.sh",
            ),
            (
                "env PASS=correct horse battery ./login",
                "env [redacted] horse [redacted] ./login",
            ),
            ("env -i A=1 ./deploy.sh", "env -i A=1 ./deploy.sh"),
            ("env A=./deploy.sh", "env A=[redacted]"),
            // The same letters, written by a bot, are no mark.
            ("echo '[redacted]'", "echo '[redacted]'"),
            ("echo 'a b' 2>&1", "echo 'a b' 2>&1"),
        ] {
            assert_eq!(parse(line).unwrap().shown(&secrets), shown, "{line}");
        }
    }

    #[test]
    fn display_round_trips() {
        for input in [
            "cargo test",
            "git commit -m 'fix it' && git push",
            "cargo test 2>&1 | tail -n 5",
        ] {
            let line = parse(input).unwrap();
            assert_eq!(parse(&line.to_string()).unwrap(), line, "{input}");
        }
    }
}
