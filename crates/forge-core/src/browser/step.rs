//! What a bot does to a page, the same in its run's own browser and in your
//! Chrome: open one, read it, click, type and press a key.

use super::{BrowserError, ElementRef, Key, PageUrl, bounded};

/// One thing done in a tab that stays open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open a page.
    Goto(PageUrl),
    /// The page's text, with the elements a bot can act on as refs.
    Snapshot,
    Act(Act),
}

/// What changes something in a page: in your Chrome, only on a site you
/// switched on.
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

impl Step {
    /// The step `command` names, with the `rest` of its words; none if it
    /// names none. A bot is told of it as it wrote it, after `under`:
    /// nothing, or `chrome `.
    pub(super) fn parse(
        under: &str,
        command: &str,
        rest: &[String],
    ) -> Option<Result<Self, BrowserError>> {
        let usage = |wants| BrowserError::Usage {
            command: format!("{under}{command}"),
            wants,
        };
        let one = |wants| match rest {
            [only] => Ok(only.as_str()),
            _ => Err(usage(wants)),
        };
        Some(match command {
            "goto" => one("one address").and_then(|url| Ok(Self::Goto(PageUrl::parse(url)?))),
            "snapshot" if rest.is_empty() => Ok(Self::Snapshot),
            "snapshot" => Err(usage("nothing more")),
            "click" => one("one element, like `@e3`")
                .and_then(ElementRef::parse)
                .map(|target| Self::Act(Act::Click(target))),
            "fill" => match rest {
                [target, text @ ..] if !text.is_empty() => filled(target, text),
                _ => Err(usage("an element and the text, like `@e1 hello`")),
            },
            "press" => one("one key, like `Enter`")
                .and_then(Key::parse)
                .map(|key| Self::Act(Act::Press(key))),
            _ => return None,
        })
    }
}

fn filled(target: &str, text: &[String]) -> Result<Step, BrowserError> {
    Ok(Step::Act(Act::Fill {
        target: ElementRef::parse(target)?,
        text: bounded(text.join(" "))?,
    }))
}
