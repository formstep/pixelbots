//! What a slash command takes after its name (spec §6.4): the list of
//! commands says it, a usage line writes it, and the form that opens when
//! some of it is missing asks for it.

use super::says::Says;

/// The words a command takes after its name, by what they stand for.
#[derive(Debug, Clone, Copy)]
pub enum Args {
    None,
    /// Words it can't run without, and what the form that asks for them
    /// says.
    Needs(&'static [Arg], &'static Says),
    /// Words it may take: `restore snapshot`.
    May(&'static str),
    /// All that's written after it, as you wrote it: one argument, or none.
    Text(&'static str),
}

/// One thing a command takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arg {
    pub name: &'static str,
    /// What to know before you fill it in; empty if there's nothing.
    pub hint: &'static str,
    pub takes: Takes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// One word you write, such as this.
    Word(&'static str),
    /// One of the words the command offers.
    One,
    /// Words it may take, which its form doesn't ask for.
    Written,
}

impl Arg {
    const fn new(name: &'static str, takes: Takes) -> Self {
        Self {
            name,
            hint: "",
            takes,
        }
    }

    /// With what to know before you fill it in.
    pub const fn hint(self, hint: &'static str) -> Self {
        Self { hint, ..self }
    }
}

pub const fn word(name: &'static str, such_as: &'static str) -> Arg {
    Arg::new(name, Takes::Word(such_as))
}

pub const fn one(name: &'static str) -> Arg {
    Arg::new(name, Takes::One)
}

/// Words it may take, written as `name` says: `[--at ref]`.
pub const fn written(name: &'static str) -> Arg {
    Arg::new(name, Takes::Written)
}

impl Args {
    /// What's written after the command's name, as the arguments it takes.
    pub fn of(self, written: &str) -> Vec<&str> {
        let whole = written.trim();
        match self {
            Self::Text(_) if whole.is_empty() => Vec::new(),
            Self::Text(_) => vec![whole],
            Self::None | Self::Needs(..) | Self::May(_) => whole.split_whitespace().collect(),
        }
    }

    /// As the list of commands shows them: `card workflow`,
    /// `[restore snapshot]`.
    pub fn shown(self) -> String {
        self.each(str::to_string)
    }

    /// As a usage line writes them: `<card> <workflow>`,
    /// `[restore snapshot]`.
    pub fn usage(self) -> String {
        self.each(|name| format!("<{name}>"))
    }

    /// Each word it needs as `write` writes it.
    fn each(self, write: fn(&str) -> String) -> String {
        let args = match self {
            Self::None => return String::new(),
            Self::May(words) | Self::Text(words) => return format!("[{words}]"),
            Self::Needs(args, _) => args,
        };
        let words = args.iter().map(|arg| match arg.takes {
            Takes::Word(_) | Takes::One => write(arg.name),
            Takes::Written => arg.name.to_string(),
        });
        words.collect::<Vec<_>>().join(" ")
    }
}
