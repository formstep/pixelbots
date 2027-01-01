//! What the words of a code block are, for their color: keywords, types,
//! names, strings, numbers and comments, and the lines a diff adds and
//! removes.
//!
//! It knows a language by its words and marks, not its grammar: enough to
//! read a snippet by, and quick enough to do on every draw. A language it
//! doesn't know is plain. What a part looks like is the app's, which reads
//! code by a port of this, held to it by a fixture (docs/spec-ios.md §8.9).

use std::ops::Range;

/// What a stretch of code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Plain,
    Keyword,
    Type,
    /// What's called, a setting's key, a command.
    Name,
    Text,
    Number,
    Comment,
    /// A line a diff adds, or removes.
    Added,
    Removed,
}

/// What tells a language's parts apart.
#[derive(Debug)]
struct Language {
    names: &'static [&'static str],
    keywords: &'static [&'static str],
    /// What starts a comment that runs to the line's end.
    comment: &'static [&'static str],
    /// What starts and ends a comment over lines.
    block: Option<(&'static str, &'static str)>,
    /// What starts and ends a string, those over lines first.
    quotes: &'static [Quote],
    words: Words,
}

#[derive(Debug, Clone, Copy)]
struct Quote {
    mark: &'static str,
    over_lines: bool,
}

/// How a language's other words are told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Words {
    /// Types start with a capital, and what's called stands before a `(`.
    Code,
    /// Keywords in any case, and nothing in a capital's name.
    Query,
    /// A key stands before this.
    Keys(char),
    /// A line starts with a command.
    Shell,
    /// Each line is one part.
    Diff,
}

const fn on_a_line(mark: &'static str) -> Quote {
    Quote {
        mark,
        over_lines: false,
    }
}

const fn over_lines(mark: &'static str) -> Quote {
    Quote {
        mark,
        over_lines: true,
    }
}

const PLAIN_QUOTES: &[Quote] = &[on_a_line("\""), on_a_line("'")];
const SLASHES: &[&str] = &["//"];
const SLASH_STARS: Option<(&str, &str)> = Some(("/*", "*/"));

/// Types in small letters, in one language or another.
const BUILT_IN: &[&str] = &[
    "bool", "boolean", "byte", "char", "double", "f32", "f64", "float", "i128", "i16", "i32",
    "i64", "i8", "int", "isize", "long", "number", "str", "string", "u128", "u16", "u32", "u64",
    "u8", "usize", "void",
];

const LANGUAGES: &[Language] = &[
    Language {
        names: &["rust", "rs"],
        keywords: &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        comment: SLASHES,
        block: SLASH_STARS,
        // A `'` starts a lifetime as often as a character.
        quotes: &[on_a_line("\"")],
        words: Words::Code,
    },
    Language {
        names: &["js", "javascript", "jsx", "ts", "typescript", "tsx", "mjs"],
        keywords: &[
            "any",
            "as",
            "async",
            "await",
            "boolean",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "else",
            "enum",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "implements",
            "import",
            "in",
            "instanceof",
            "interface",
            "let",
            "new",
            "null",
            "number",
            "of",
            "private",
            "public",
            "readonly",
            "return",
            "static",
            "string",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "type",
            "typeof",
            "undefined",
            "var",
            "void",
            "while",
            "yield",
        ],
        comment: SLASHES,
        block: SLASH_STARS,
        quotes: &[over_lines("`"), on_a_line("\""), on_a_line("'")],
        words: Words::Code,
    },
    Language {
        names: &["python", "py"],
        keywords: &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "self", "True", "try", "while", "with", "yield",
        ],
        comment: &["#"],
        block: None,
        quotes: &[
            over_lines("\"\"\""),
            over_lines("'''"),
            on_a_line("\""),
            on_a_line("'"),
        ],
        words: Words::Code,
    },
    Language {
        names: &["go", "golang"],
        keywords: &[
            "bool",
            "break",
            "byte",
            "case",
            "chan",
            "const",
            "continue",
            "default",
            "defer",
            "else",
            "error",
            "false",
            "for",
            "func",
            "go",
            "if",
            "import",
            "int",
            "interface",
            "map",
            "nil",
            "package",
            "range",
            "return",
            "select",
            "string",
            "struct",
            "switch",
            "true",
            "type",
            "var",
        ],
        comment: SLASHES,
        block: SLASH_STARS,
        quotes: &[over_lines("`"), on_a_line("\""), on_a_line("'")],
        words: Words::Code,
    },
    Language {
        names: &[
            "c", "h", "cpp", "c++", "cs", "csharp", "java", "kotlin", "kt", "swift", "php", "dart",
            "scala",
        ],
        keywords: &[
            "abstract",
            "bool",
            "boolean",
            "break",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "false",
            "final",
            "finally",
            "float",
            "for",
            "fun",
            "func",
            "guard",
            "if",
            "implements",
            "import",
            "in",
            "int",
            "interface",
            "let",
            "long",
            "namespace",
            "new",
            "nil",
            "null",
            "nullptr",
            "override",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "self",
            "static",
            "string",
            "struct",
            "super",
            "switch",
            "template",
            "this",
            "throw",
            "true",
            "try",
            "typedef",
            "typename",
            "using",
            "val",
            "var",
            "virtual",
            "void",
            "when",
            "while",
        ],
        comment: SLASHES,
        block: SLASH_STARS,
        quotes: PLAIN_QUOTES,
        words: Words::Code,
    },
    Language {
        names: &["ruby", "rb", "elixir", "ex"],
        keywords: &[
            "and", "begin", "case", "class", "def", "do", "else", "elsif", "end", "ensure",
            "false", "for", "if", "in", "module", "nil", "not", "or", "require", "rescue",
            "return", "self", "then", "true", "unless", "until", "when", "while", "yield",
        ],
        comment: &["#"],
        block: None,
        quotes: PLAIN_QUOTES,
        words: Words::Code,
    },
    Language {
        names: &["sql", "sqlite", "postgres", "postgresql", "mysql"],
        keywords: &[
            "add",
            "all",
            "alter",
            "and",
            "as",
            "asc",
            "begin",
            "between",
            "by",
            "case",
            "column",
            "commit",
            "constraint",
            "create",
            "default",
            "delete",
            "desc",
            "distinct",
            "drop",
            "else",
            "end",
            "exists",
            "foreign",
            "from",
            "group",
            "having",
            "if",
            "in",
            "index",
            "inner",
            "insert",
            "into",
            "is",
            "join",
            "key",
            "left",
            "like",
            "limit",
            "not",
            "null",
            "on",
            "or",
            "order",
            "outer",
            "primary",
            "references",
            "returning",
            "right",
            "rollback",
            "select",
            "set",
            "table",
            "then",
            "union",
            "unique",
            "update",
            "values",
            "when",
            "where",
            "with",
        ],
        comment: &["--"],
        block: SLASH_STARS,
        quotes: PLAIN_QUOTES,
        words: Words::Query,
    },
    Language {
        names: &[
            "sh",
            "bash",
            "zsh",
            "shell",
            "console",
            "shellsession",
            "fish",
        ],
        keywords: &[
            "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if",
            "in", "local", "return", "set", "then", "until", "while",
        ],
        comment: &["#"],
        block: None,
        quotes: PLAIN_QUOTES,
        words: Words::Shell,
    },
    Language {
        names: &["toml", "ini", "env", "dotenv", "conf"],
        keywords: &["true", "false"],
        comment: &["#"],
        block: None,
        quotes: &[
            over_lines("\"\"\""),
            over_lines("'''"),
            on_a_line("\""),
            on_a_line("'"),
        ],
        words: Words::Keys('='),
    },
    Language {
        names: &["json", "jsonc", "json5"],
        keywords: &["true", "false", "null"],
        comment: SLASHES,
        block: SLASH_STARS,
        quotes: PLAIN_QUOTES,
        words: Words::Keys(':'),
    },
    Language {
        names: &["yaml", "yml"],
        keywords: &["true", "false", "null", "yes", "no", "on", "off"],
        comment: &["#"],
        block: None,
        quotes: PLAIN_QUOTES,
        words: Words::Keys(':'),
    },
    Language {
        names: &["diff", "patch"],
        keywords: &[],
        comment: &[],
        block: None,
        quotes: &[],
        words: Words::Diff,
    },
];

/// What the last line left open.
#[derive(Debug, Clone, Copy)]
struct Open {
    until: &'static str,
    part: Part,
}

/// Reads a code block's lines, each after the ones above it.
#[derive(Debug)]
pub struct Reader {
    language: Option<&'static Language>,
    open: Option<Open>,
}

impl Reader {
    /// A reader of what a code block names as its `language`.
    pub fn of(language: &str) -> Self {
        // `rust,ignore` and `ts title=x` name one too.
        let end = language.find(|c: char| c.is_whitespace() || ",{:".contains(c));
        let named = language[..end.unwrap_or(language.len())].to_ascii_lowercase();
        let known = LANGUAGES.iter().find(|l| l.names.contains(&named.as_str()));
        Self {
            language: known,
            open: None,
        }
    }

    /// Whether it's a language whose parts are told apart.
    pub fn knows(&self) -> bool {
        self.language.is_some()
    }

    /// The parts of `line`, in order, from its first byte to its last.
    pub fn line(&mut self, line: &str) -> Vec<(Range<usize>, Part)> {
        let mut parts: Vec<(Range<usize>, Part)> = Vec::new();
        let mut add = |at: Range<usize>, part| match parts.last_mut() {
            _ if at.is_empty() => {}
            Some((last, same)) if *same == part => last.end = at.end,
            _ => parts.push((at, part)),
        };
        let Some(language) = self.language else {
            add(0..line.len(), Part::Plain);
            return parts;
        };
        if language.words == Words::Diff {
            add(0..line.len(), diffed(line));
            return parts;
        }
        let mut pos = 0;
        while pos < line.len() {
            let (end, part) = match self.open.take() {
                Some(open) => self.goes_on(line, pos, pos, open),
                None => self.next(language, line, pos),
            };
            add(pos..end, part);
            pos = end;
        }
        parts
    }

    /// Where what's `open`, which started at `start`, ends in `line`,
    /// looked for from `from`; the line's end if it goes on below.
    fn goes_on(&mut self, line: &str, start: usize, from: usize, open: Open) -> (usize, Part) {
        debug_assert!(start <= from);
        if let Some(end) = closed(line, from, open.until) {
            return (end, open.part);
        }
        self.open = Some(open);
        (line.len(), open.part)
    }

    /// The part that starts at `pos`, and where it ends.
    fn next(&mut self, language: &'static Language, line: &str, pos: usize) -> (usize, Part) {
        let rest = &line[pos..];
        let first = rest.chars().next().expect("a character is left");
        if language.comments(line, pos) {
            return (line.len(), Part::Comment);
        }
        if let Some((start, until)) = language.block
            && rest.starts_with(start)
        {
            let part = Part::Comment;
            return self.goes_on(line, pos, pos + start.len(), Open { until, part });
        }
        if let Some(quote) = language.quotes.iter().find(|q| rest.starts_with(q.mark)) {
            let from = pos + quote.mark.len();
            let (until, part) = (quote.mark, Part::Text);
            if quote.over_lines {
                return self.goes_on(line, pos, from, Open { until, part });
            }
            let end = closed(line, from, until).unwrap_or(line.len());
            return (end, language.keyed(line, pos, end).unwrap_or(part));
        }
        if first == '\'' && language.words == Words::Code {
            return (character(line, pos), Part::Text);
        }
        if first.is_ascii_digit() {
            let more = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
            let end = pos + rest.find(|c| !more(c)).unwrap_or(rest.len());
            // `1..5` is a number, two dots and a number.
            let end = line[pos..end].find("..").map_or(end, |dots| pos + dots);
            return (end, Part::Number);
        }
        if language.is_word(first) {
            let end = pos + rest.find(|c| !language.is_word(c)).unwrap_or(rest.len());
            return (end, language.word(line, pos, end));
        }
        (pos + first.len_utf8(), Part::Plain)
    }
}

impl Language {
    /// Whether a comment to the line's end starts at `pos` of `line`.
    fn comments(&self, line: &str, pos: usize) -> bool {
        let before = line[..pos].chars().next_back();
        self.comment.iter().any(|mark| {
            // `$#` and `a#b` are no comment, nor is an address's `//`.
            let stands = match *mark {
                "#" => before.is_none_or(char::is_whitespace),
                "//" => before != Some(':'),
                _ => true,
            };
            stands && line[pos..].starts_with(mark)
        })
    }

    fn is_word(&self, c: char) -> bool {
        let more = match self.words {
            Words::Keys(_) => "_-.",
            Words::Shell => "_-./",
            _ => "_",
        };
        c.is_alphanumeric() || more.contains(c)
    }

    /// What the word of `line` from `pos` to `end` is.
    fn word(&self, line: &str, pos: usize, end: usize) -> Part {
        let word = &line[pos..end];
        let keyword = match self.words {
            Words::Query => self.keywords.contains(&word.to_ascii_lowercase().as_str()),
            _ => self.keywords.contains(&word),
        };
        let after = &line[end..];
        match self.words {
            _ if keyword => Part::Keyword,
            Words::Keys(_) => self.keyed(line, pos, end).unwrap_or(Part::Plain),
            Words::Shell if starts_a_command(&line[..pos]) => Part::Name,
            Words::Code if after.starts_with('(') || after.starts_with("!(") => Part::Name,
            Words::Code if word.starts_with(char::is_uppercase) || BUILT_IN.contains(&word) => {
                Part::Type
            }
            Words::Query if after.starts_with('(') => Part::Name,
            _ => Part::Plain,
        }
    }

    /// A key, if `line` has one from `pos` to `end`: at its start, or where
    /// a new one may stand, and before the mark that sets it.
    fn keyed(&self, line: &str, pos: usize, end: usize) -> Option<Part> {
        let Words::Keys(mark) = self.words else {
            return None;
        };
        let before = line[..pos].trim_end();
        let starts = before.is_empty() || before.ends_with(['{', ',', '-']);
        let sets = line[end..].trim_start().starts_with(mark);
        // `[table]` names one, on a line of its own.
        let table = mark == '=' && before.trim_start_matches('[').is_empty();
        let named = table && !before.is_empty() && line[end..].starts_with(']');
        (starts && sets || named).then_some(Part::Name)
    }
}

/// Whether what follows `before` on its line is a command's name.
fn starts_a_command(before: &str) -> bool {
    let before = before.trim_end();
    before.is_empty() || before.ends_with(['|', '&', ';', '(']) || matches!(before, "$" | "%")
}

/// Where `until` ends in `line`, from `from` on, past what a backslash
/// keeps.
fn closed(line: &str, from: usize, until: &str) -> Option<usize> {
    let mut pos = from;
    while let Some(c) = line[pos..].chars().next() {
        if line[pos..].starts_with(until) {
            return Some(pos + until.len());
        }
        pos += c.len_utf8();
        if c == '\\' {
            pos += line[pos..].chars().next().map_or(0, char::len_utf8);
        }
    }
    None
}

/// Where the character literal at `pos` ends; just after its `'` if it's a
/// lifetime.
fn character(line: &str, pos: usize) -> usize {
    let from = pos + 1;
    match closed(line, from, "'") {
        Some(end) if line[from..end - 1].starts_with('\\') => end,
        Some(end) if line[from..end - 1].chars().count() == 1 => end,
        _ => from,
    }
}

/// What a whole line of a diff is.
fn diffed(line: &str) -> Part {
    if ["+++", "---", "@@", "diff ", "index "]
        .iter()
        .any(|head| line.starts_with(head))
    {
        return Part::Comment;
    }
    match line.bytes().next() {
        Some(b'+') => Part::Added,
        Some(b'-') => Part::Removed,
        _ => Part::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of `code`'s lines that aren't plain, each with its words.
    fn read<'a>(language: &str, code: &'a str) -> Vec<(&'a str, Part)> {
        let mut reader = Reader::of(language);
        code.lines()
            .flat_map(|line| {
                let parts = reader.line(line);
                let whole: usize = parts.iter().map(|(at, _)| at.len()).sum();
                assert_eq!(whole, line.len(), "every byte once: {line:?}");
                parts
                    .into_iter()
                    .filter(|(_, part)| *part != Part::Plain)
                    .map(|(at, part)| (&line[at], part))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn rust_has_its_words_types_calls_strings_and_comments() {
        use Part::{Comment, Keyword, Name, Number, Text, Type};
        assert_eq!(
            read(
                "rust",
                "pub fn add<'a>(n: &'a Clock) { n.wait(1_000, \"a \\\" b\"); } // so"
            ),
            [
                ("pub", Keyword),
                ("fn", Keyword),
                ("add", Part::Plain),
                ("'", Text),
                ("'", Text),
                ("Clock", Type),
                ("wait", Name),
                ("1_000", Number),
                ("\"a \\\" b\"", Text),
                ("// so", Comment),
            ]
            .into_iter()
            .filter(|(_, part)| *part != Part::Plain)
            .collect::<Vec<_>>()
        );
        assert_eq!(
            read("rs", "for c in '\\n'..='x' {}"),
            [
                ("for", Keyword),
                ("in", Keyword),
                ("'\\n'", Text),
                ("'x'", Text)
            ]
        );
    }

    #[test]
    fn a_comment_or_a_string_goes_on_over_lines_until_it_ends() {
        use Part::{Comment, Keyword, Text};
        assert_eq!(
            read("ts", "/* one\ntwo */ let a = `x\ny`;"),
            [
                ("/* one", Comment),
                ("two */", Comment),
                ("let", Keyword),
                ("`x", Text),
                ("y`", Text),
            ]
        );
        // A plain string that never closes ends with its line.
        assert_eq!(
            read("ts", "'open\nlet"),
            [("'open", Text), ("let", Keyword)]
        );
    }

    #[test]
    fn settings_have_keys_and_a_shell_line_a_command() {
        use Part::{Comment, Keyword, Name, Number, Text};
        assert_eq!(
            read("toml", "[a.b]\nmax-runs = 3 # few\non = true"),
            [
                ("a.b", Name),
                ("max-runs", Name),
                ("3", Number),
                ("# few", Comment),
                ("on", Name),
                ("true", Keyword),
            ]
        );
        assert_eq!(
            read("json", r#"{ "a": "b", "c": null }"#),
            [
                ("\"a\"", Name),
                ("\"b\"", Text),
                ("\"c\"", Name),
                ("null", Keyword),
            ]
        );
        assert_eq!(
            read("bash", "$ cargo test | grep 'x' # y"),
            [
                ("cargo", Name),
                ("grep", Name),
                ("'x'", Text),
                ("# y", Comment),
            ]
        );
    }

    #[test]
    fn a_diff_is_read_by_its_lines() {
        use Part::{Added, Comment, Removed};
        assert_eq!(
            read("diff", "--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new\n same"),
            [
                ("--- a", Comment),
                ("+++ b", Comment),
                ("@@ -1 +1 @@", Comment),
                ("-old", Removed),
                ("+new", Added),
            ]
        );
    }

    #[test]
    fn a_language_it_doesnt_know_and_none_at_all_are_plain() {
        for language in ["", "brainfuck", "text"] {
            assert_eq!(read(language, "fn main() { \"x\" }"), []);
        }
        assert!(!read("rust,ignore", "fn main() {}").is_empty());
        assert!(!read("Rust", "fn main() {}").is_empty());
    }

    /// What `Syntax` in apps/ios tells apart too: its test reads this
    /// (docs/spec-ios.md §8.9).
    #[test]
    fn the_iphone_app_colors_code_the_same() {
        let samples = [
            ("", "fn main() { \"x\" }"),
            (
                "rust,ignore",
                "pub fn add<'a>(n: &'a Clock) { n.wait(1_000, \"a \\\" b\"); } // so\n\
                 for c in '\\n'..='x' { a[1..5]; print!(\"é\") } /* on\n over */ let x: u32 = 2.5;",
            ),
            ("ts", "/* one\ntwo */ let a = `x\ny`;\n'open\nlet é('ü\\"),
            (
                "py",
                "s = \"\"\"a\nb\"\"\" # c\nclass A(B): a#b\n    x = '''y'''",
            ),
            (
                "sql",
                "SELECT count(id) FROM Users -- all\nWHERE a = 'it' /* x */",
            ),
            (
                "bash",
                "$ cargo test | grep 'x' # y\n./a.sh $# && FOO=1 ls -la; if true",
            ),
            (
                "toml",
                "[a.b]\nmax-runs = 3 # few\non = true\n[[c]]\n\"k\" = 'v'",
            ),
            ("json", r#"{ "a": "b", "c": null, "d": [1, -2e5] } // z"#),
            ("yaml", "url: https://a.b/c\n- name: x # y\n  on: yes"),
            (
                "diff",
                "diff --git a b\n--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new\n same\n",
            ),
        ];
        let samples = samples.map(|(language, code)| (language.to_string(), code.to_string()));
        // Each word it knows, under each of the names it knows.
        let words = LANGUAGES.iter().map(|language| {
            let mut words = language.keywords.join(" ");
            words = format!("x {words}\n{}", BUILT_IN.join(" "));
            (language.names.join(" "), words)
        });
        let cases = samples.into_iter().chain(words).map(|(language, code)| {
            // The first name says it for all: they're one language.
            let mut reader = Reader::of(&language);
            let lines = code.split('\n').map(|line| {
                let parts = reader.line(line).into_iter();
                let parts = parts.map(|(at, part)| format!("{part:?} {at:?}").to_lowercase());
                parts.collect::<Vec<_>>()
            });
            let lines: Vec<_> = lines.collect();
            serde_json::json!({ "language": language, "code": code, "lines": lines })
        });
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../forge/tests/phone/syntax.json"
        );
        forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
    }

    #[test]
    fn addresses_and_odd_characters_dont_confuse_it() {
        use Part::{Name, Text};
        assert_eq!(read("yaml", "url: https://a.b/c"), [("url", Name)]);
        assert_eq!(
            read("js", "é('ü\\"),
            [("é", Name), ("'ü\\", Text)],
            "a backslash at the end keeps nothing"
        );
    }
}
