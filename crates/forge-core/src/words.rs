//! The words that say what a text is about, and which names share some with
//! it. No model compares them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// Words too common to say what a text is about.
const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "been", "before", "but", "by", "can", "could", "did", "do", "does", "for", "from", "had",
    "has", "have", "he", "her", "here", "his", "how", "if", "in", "into", "is", "it", "its",
    "just", "me", "my", "no", "not", "now", "of", "on", "or", "our", "out", "please", "she", "so",
    "some", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this",
    "those", "to", "up", "us", "was", "we", "were", "what", "when", "where", "which", "who", "why",
    "will", "with", "would", "you", "your",
];

/// The distinct words of `text` that aren't too common, in lowercase and in
/// order. Letters and digits alone, so none is read as query syntax.
pub fn telling(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let word = word.to_lowercase();
        if word.chars().count() >= 2
            && !STOP_WORDS.contains(&word.as_str())
            && !words.contains(&word)
        {
            words.push(word);
        }
    }
    words
}

/// The best `most` of `items` whose names share a word with `text`.
///
/// The singular and the plural are one word. A word that fewer names have
/// says more, so what shares such a one comes first; equals stay in the order
/// given. A number is no word here: dates would match.
pub fn sharing<T>(text: &str, items: impl IntoIterator<Item = (T, String)>, most: usize) -> Vec<T> {
    let asked = singulars(text);
    let shared: Vec<(T, Vec<String>)> = items
        .into_iter()
        .map(|(item, name)| {
            (
                item,
                singulars(&name).intersection(&asked).cloned().collect(),
            )
        })
        .filter(|(_, words): &(T, Vec<String>)| !words.is_empty())
        .collect();
    let mut names_with: BTreeMap<&str, usize> = BTreeMap::new();
    for word in shared.iter().flat_map(|(_, words)| words) {
        *names_with.entry(word).or_default() += 1;
    }
    let says = |words: &[String]| -> usize {
        let each = words.iter().map(|word| 1000 / names_with[word.as_str()]);
        each.sum()
    };
    let mut ranked: Vec<(usize, usize)> = shared
        .iter()
        .enumerate()
        .map(|(at, (_, words))| (says(words), at))
        .collect();
    ranked.sort_by_key(|&(says, at)| (Reverse(says), at));
    let mut items: Vec<Option<T>> = shared.into_iter().map(|(item, _)| Some(item)).collect();
    let best = ranked.into_iter().take(most);
    best.filter_map(|(_, at)| items[at].take()).collect()
}

/// The telling words of `text` that aren't numbers, each in the singular.
fn singulars(text: &str) -> BTreeSet<String> {
    let words = telling(text).into_iter();
    let words = words.filter(|word| !word.chars().all(char::is_numeric));
    words.map(singular).collect()
}

/// `word` without the ending of an English plural. It needn't be a word
/// then, as long as one and many come to the same.
fn singular(word: String) -> String {
    if word.chars().count() <= 3 || word.ends_with("ss") {
        return word;
    }
    if let Some(stem) = word.strip_suffix("ies") {
        return format!("{stem}y");
    }
    word.strip_suffix('s').map_or(word.clone(), Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(text: &str, names: &[&'static str]) -> Vec<&'static str> {
        sharing(text, names.iter().map(|&name| (name, name.to_string())), 2)
    }

    #[test]
    fn names_that_share_a_word_are_found_in_the_singular_and_the_plural() {
        let names = ["A memory of a project", "Boards name columns", "Glossary"];
        assert_eq!(best("the MEMORIES?", &names), ["A memory of a project"]);
        assert_eq!(best("a column", &names), ["Boards name columns"]);
        assert_eq!(best("what is it about", &names), [""; 0]);
        assert_eq!(best("", &names), [""; 0]);
    }

    #[test]
    fn a_rarer_word_says_more_and_equals_stay_in_order() {
        let names = ["Card one", "Card two", "Card three", "Relay"];
        assert_eq!(best("a card on the relay", &names), ["Relay", "Card one"]);
        assert_eq!(best("card three", &names), ["Card three", "Card one"]);
    }

    #[test]
    fn a_date_shares_nothing_with_a_numbered_name() {
        assert_eq!(best("since 2026-12-30", &["30. Files", "12. Git"]), [""; 0]);
    }
}
