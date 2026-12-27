//! A bot's question to you: how it's shown, and what you said.

use super::{OUTSIDE, SET_IN, set_in};
use forge::text::clean;
use forge_proto::{QuestionAsk, Said};

/// The question whole, its choices by number, and what you `said`, if you
/// did.
pub(super) fn asked(q: &QuestionAsk, said: Option<&Said>) -> Vec<String> {
    let mut out = vec![format!("  asks:    {}", set_in(&q.question))];
    if q.tainted {
        out.push(OUTSIDE.into());
        out.push(format!("{}{SECRET}", " ".repeat(SET_IN)));
    }
    let numbered = q.choices.iter().zip(1..);
    out.extend(numbered.map(|(choice, n)| format!("  choice {n}: {}", clean(choice))));
    out.extend(said.map(|said| match said {
        Said::Choice(n) => format!("  you said: choice {n}"),
        Said::Text(words) => format!("  you said: {}", set_in(words)),
    }));
    out
}

/// Said of a question whose words may be from outside.
const SECRET: &str = "don't answer it with a secret";
