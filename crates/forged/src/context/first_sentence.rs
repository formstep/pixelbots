//! What a bot's reply says first: bots say what came of their work before the
//! rest, so its first sentence stands for it (ADR 41). The TUI's factory page
//! finds the same one, by the marks it draws; here they're only taken off.

/// The first sentence of `reply` that says something, without its marks:
/// not a heading, a table or code, nor a sentence of one word, as `Hi!` is,
/// if there's another. `None` for a reply without words.
pub(super) fn first_sentence(reply: &str) -> Option<String> {
    let (mut said, mut headings) = (Vec::new(), Vec::new());
    let mut in_code = false;
    for line in reply.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
        } else if in_code || line.starts_with('|') || !line.contains(char::is_alphanumeric) {
        } else if line.starts_with('#') {
            headings.push(unmarked(line));
        } else {
            said.extend(sentences(&unmarked(line)));
        }
    }
    let more_than_a_word = said.iter().position(|sentence| sentence.contains(' '));
    let first = more_than_a_word.unwrap_or_default();
    said.into_iter().nth(first).or(headings.into_iter().next())
}

/// `line` without what marks it up: what opens it, and marks around words.
fn unmarked(line: &str) -> String {
    let line = line.trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let line = match numbered.strip_prefix(". ") {
        Some(item) if numbered.len() < line.len() => item,
        _ => line,
    };
    line.replace(['*', '`'], "")
}

/// The sentences of `line`: each ends at a stop before a blank and what may
/// start another.
fn sentences(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut from = 0;
    for (at, c) in line.char_indices() {
        let next = at + c.len_utf8();
        let rest = &line[next..];
        let starts_another = rest.trim_start().chars().next();
        if matches!(c, '.' | '!' | '?' | '…')
            && rest.starts_with(char::is_whitespace)
            && starts_another.is_some_and(|c| !c.is_lowercase())
        {
            found.push(line[from..next].trim().to_string());
            from = next;
        }
    }
    found.push(line[from..].trim().to_string());
    found
}

#[cfg(test)]
mod tests {
    use super::first_sentence;

    /// The factory page shows the same one.
    #[test]
    fn a_reply_is_told_by_its_first_sentence_that_says_something() {
        for (reply, sentence) in forge_testkit::overview::FIRST_SENTENCES {
            assert_eq!(first_sentence(reply).as_deref(), *sentence, "{reply:?}");
        }
    }
}
