//! What a snapshot keeps besides `HEAD` and the worktree (spec §8.6).

use serde::{Deserialize, Serialize};

/// A ref or a stash entry a snapshot keeps, with the commit it led to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, from = "Stored")]
pub enum Saved {
    /// A ref, by the name git listed it under.
    Ref {
        #[serde(rename = "ref")]
        name: String,
        commit: String,
    },
    /// A stash entry, by where it was in the list (`stash@{1}` is 1).
    Stash { stash: usize, commit: String },
}

impl Saved {
    /// The commit it led to.
    pub fn commit(&self) -> &str {
        match self {
            Self::Ref { commit, .. } | Self::Stash { commit, .. } => commit,
        }
    }

    /// As git names it: the ref, or `stash@{<n>}`.
    pub fn name(&self) -> String {
        match self {
            Self::Ref { name, .. } => name.clone(),
            Self::Stash { stash, .. } => format!("stash@{{{stash}}}"),
        }
    }
}

/// A saved entry as written, now or before entries were typed: a pair of
/// name and commit, where a stash entry's name ends in `@{<n>}`
/// (`stash@{1}`, or `refs/stash@{1}` as a command named it).
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Ref {
        #[serde(rename = "ref")]
        name: String,
        commit: String,
    },
    Stash {
        stash: usize,
        commit: String,
    },
    Pair(String, String),
}

impl From<Stored> for Saved {
    fn from(stored: Stored) -> Self {
        match stored {
            Stored::Ref { name, commit } => Self::Ref { name, commit },
            Stored::Stash { stash, commit } => Self::Stash { stash, commit },
            Stored::Pair(name, commit) => match stash_entry(&name) {
                Some(stash) => Self::Stash { stash, commit },
                None => Self::Ref { name, commit },
            },
        }
    }
}

/// `n` for a name ending in `@{<n>}`.
fn stash_entry(name: &str) -> Option<usize> {
    let (_, entry) = name.rsplit_once("@{")?;
    entry.strip_suffix('}')?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_entries_read_as_written_now_and_before() {
        let saved = [
            Saved::Ref {
                name: "refs/tags/v1".into(),
                commit: "a1".into(),
            },
            Saved::Stash {
                stash: 1,
                commit: "b2".into(),
            },
        ];
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(
            text,
            r#"[{"ref":"refs/tags/v1","commit":"a1"},{"stash":1,"commit":"b2"}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<Saved>>(&text).unwrap(), saved);
        // Before entries were typed, a stash entry was told by its name.
        let old = r#"[["refs/tags/v1","a1"],["stash@{1}","b2"],["refs/stash@{1}","b2"]]"#;
        let read: Vec<Saved> = serde_json::from_str(old).unwrap();
        assert_eq!(read[..2], saved);
        assert_eq!(read[2], saved[1], "a stash entry by its full name");
        assert_eq!(saved[1].name(), "stash@{1}");
    }
}
