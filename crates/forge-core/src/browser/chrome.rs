//! `forge browser chrome …` (ADR 43): what a bot does in a tab of its own in
//! your Chrome, through Forge Reader. The commands are spelled as for the
//! run's own browser; fewer are there, as you're signed in.

use super::{BrowserCommand, BrowserError, ElementRef, Key, PageUrl};

/// One command for a tab in your Chrome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChromeCommand {
    Step(Step),
    /// Close the tab.
    Close,
}

/// What's done in the tab, which stays open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open a page: an `https` one, as the reader opens no other.
    Goto(PageUrl),
    /// The page's text, with the elements a bot can act on as refs.
    Snapshot,
    Act(Act),
}

/// What changes something in a page: only on a site you switched on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Click(ElementRef),
    /// Type `text` into an element, replacing what it holds.
    Fill {
        target: ElementRef,
        text: String,
    },
    Press(Key),
}

impl ChromeCommand {
    /// The command in `words`, the ones after `forge browser chrome`.
    pub fn parse(words: &[String]) -> Result<Self, BrowserError> {
        let Some((command, rest)) = words.split_first() else {
            return Err(BrowserError::Usage {
                command: "chrome",
                wants: "a command: goto, snapshot, click, fill, press or close",
            });
        };
        let refused = || BrowserError::NotInChrome(command.clone());
        if command == "close" {
            return if rest.is_empty() {
                Ok(Self::Close)
            } else {
                Err(BrowserError::Usage {
                    command: "chrome close",
                    wants: "nothing more",
                })
            };
        }
        if !["goto", "snapshot", "click", "fill", "press"].contains(&command.as_str()) {
            return Err(refused());
        }
        let step = match BrowserCommand::parse(words)? {
            BrowserCommand::Goto(url) => Step::Goto(PageUrl::parse_https(url.as_str())?),
            BrowserCommand::Snapshot => Step::Snapshot,
            BrowserCommand::Click(target) => Step::Act(Act::Click(target)),
            BrowserCommand::Fill { target, text } => Step::Act(Act::Fill { target, text }),
            BrowserCommand::Press(key) => Step::Act(Act::Press(key)),
            BrowserCommand::Viewport { .. }
            | BrowserCommand::Screenshot(_)
            | BrowserCommand::Console
            | BrowserCommand::Eval(_) => return Err(refused()),
        };
        Ok(Self::Step(step))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<ChromeCommand, BrowserError> {
        let words: Vec<String> = line.split(' ').map(String::from).collect();
        ChromeCommand::parse(&words)
    }

    #[test]
    fn each_command_reads_its_words() {
        let fill = Act::Fill {
            target: ElementRef(1),
            text: "hello  there".into(),
        };
        for (line, step) in [
            (
                "goto https://example.com/a",
                Step::Goto(PageUrl::parse("https://example.com/a").unwrap()),
            ),
            ("snapshot", Step::Snapshot),
            ("click @e3", Step::Act(Act::Click(ElementRef(3)))),
            ("fill @e1 hello  there", Step::Act(fill)),
            (
                "press Enter",
                Step::Act(Act::Press(Key::parse("Enter").unwrap())),
            ),
        ] {
            assert_eq!(parse(line), Ok(ChromeCommand::Step(step)), "{line}");
        }
        assert_eq!(parse("close"), Ok(ChromeCommand::Close));
    }

    /// You're signed in there: a bot's own code runs in no page of it, and
    /// it opens no address that anyone on the way could read.
    #[test]
    fn what_your_chrome_doesnt_do_for_a_bot_is_refused() {
        for line in [
            "eval document.cookie",
            "eval",
            "console",
            "viewport 375x812",
            "screenshot shots/a.png",
            "read https://example.com/",
            "chrome snapshot",
            "Click @e3",
            "",
        ] {
            let refused = parse(line).unwrap_err().to_string();
            assert!(
                refused.contains("they are goto, snapshot, click, fill, press and close"),
                "{line}: {refused}"
            );
        }
        for (line, why) in [
            ("goto http://example.com/", "isn't an `https` address"),
            ("goto https://me:pw@example.com/", "a name or password"),
            ("goto file:///etc/passwd", "isn't a web address"),
            ("goto chrome://settings", "isn't a web address"),
            ("goto", "takes one address"),
            ("goto https://a.test/ https://b.test/", "takes one address"),
            ("snapshot now", "takes nothing more"),
            ("close now", "takes nothing more"),
            ("click e3", "isn't an element"),
            ("click", "takes one element"),
            ("fill @e1", "takes an element and the text"),
            ("press F13", "isn't a key"),
        ] {
            let refused = parse(line).unwrap_err().to_string();
            assert!(refused.contains(why), "{line}: {refused}");
        }
        let none = ChromeCommand::parse(&[]).unwrap_err().to_string();
        assert!(none.contains("takes a command"), "{none}");
        let long = format!("fill @e1 {}", "x".repeat(super::super::MAX_TEXT + 1));
        assert_eq!(parse(&long), Err(BrowserError::TooLong));
    }
}
