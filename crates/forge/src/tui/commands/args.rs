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
    /// All you write, to the end, such as this.
    Text(&'static str),
    /// The same, or nothing: only a card's form asks for it.
    May(&'static str),
    /// As `May`, in as many lines as you like.
    Lines(&'static str),
    /// One of the words the command offers.
    One,
    /// One or more of them.
    Several,
    /// Text after ` : `, if you want to say it. The list of commands has no
    /// room to name it.
    Purpose(&'static str),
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

pub const fn text(name: &'static str, such_as: &'static str) -> Arg {
    Arg::new(name, Takes::Text(such_as))
}

pub const fn one(name: &'static str) -> Arg {
    Arg::new(name, Takes::One)
}

pub const fn several(name: &'static str) -> Arg {
    Arg::new(name, Takes::Several).hint("one or more")
}

pub const fn purpose(such_as: &'static str) -> Arg {
    Arg::new("what it's for", Takes::Purpose(such_as)).hint("may stay empty")
}

/// Words it may take, written as `name` says: `[--at ref]`.
pub const fn written(name: &'static str) -> Arg {
    Arg::new(name, Takes::Written)
}

impl Args {
    /// As the list of commands shows them: `name bots…`,
    /// `[restore snapshot]`.
    pub fn shown(self) -> String {
        self.each(str::to_string)
    }

    /// As a usage line writes them: `<name> <bots…>`, `[restore snapshot]`.
    pub fn usage(self) -> String {
        self.each(|name| format!("<{name}>"))
    }

    /// Each word it needs as `write` writes it.
    fn each(self, write: fn(&str) -> String) -> String {
        let args = match self {
            Self::None => return String::new(),
            Self::May(words) => return format!("[{words}]"),
            Self::Needs(args, _) => args,
        };
        let words = args.iter().filter_map(|arg| match arg.takes {
            Takes::Word(_) | Takes::Text(_) | Takes::One => Some(write(arg.name)),
            Takes::Several => Some(write(&format!("{}…", arg.name))),
            Takes::Purpose(_) | Takes::May(_) | Takes::Lines(_) => None,
            Takes::Written => Some(arg.name.to_string()),
        });
        words.collect::<Vec<_>>().join(" ")
    }
}
