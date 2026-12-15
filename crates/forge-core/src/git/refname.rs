//! Ref names as a Mac's disk takes them.

/// A ref's full name (`refs/tags/v1`), or the start of one.
///
/// A Mac's disk ignores case, while git compares names byte for byte: the
/// loose ref git writes for `refs/TAGS/v1` is the file `refs/tags/v1`,
/// which hides a packed `refs/tags/v1`. So two names are the same ref
/// when they match in any ASCII case, and every comparison goes through
/// [`RefName::is`] or [`RefName::starts`]. The disk also takes some other
/// letters for ASCII ones (`ſ` for `s`, `ﬆ` for `st`), which no comparison
/// here follows: a bot can't write or delete a ref whose name isn't ASCII
/// (see [`RefName::is_ascii`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefName(String);

impl RefName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `name`, as git lists it, is this ref on a Mac's disk.
    pub fn is(&self, name: &str) -> bool {
        self.0.eq_ignore_ascii_case(name)
    }

    /// Whether `name`, as git lists it, starts with this on a Mac's disk:
    /// for a pattern's prefix (`refs/tags/`).
    pub fn starts(&self, name: &str) -> bool {
        name.as_bytes()
            .get(..self.0.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(self.0.as_bytes()))
    }

    /// Whether `prefix` is the start of this name on a Mac's disk.
    pub fn starts_with(&self, prefix: &str) -> bool {
        RefName::from(prefix).starts(&self.0)
    }

    /// Whether the name is in ASCII, which a bot's must be wherever git
    /// writes or deletes the ref.
    pub fn is_ascii(&self) -> bool {
        self.0.is_ascii()
    }
}

impl From<&str> for RefName {
    fn from(name: &str) -> Self {
        Self(name.to_string())
    }
}

impl From<String> for RefName {
    fn from(name: String) -> Self {
        Self(name)
    }
}

impl std::fmt::Display for RefName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::RefName;

    #[test]
    fn a_name_is_the_ref_the_disk_takes_it_for() {
        let stash = RefName::from("refs/stash");
        for name in ["refs/stash", "refs/Stash", "refs/STASH", "REFS/stash"] {
            assert!(stash.is(name), "{name}");
        }
        // Other refs; a Mac's disk takes the first two for `refs/stash`,
        // which is why a bot can't name them (`is_ascii`).
        for name in [
            "refs/\u{17F}tash",
            "refs/\u{FB06}ash",
            "refs/stash/x",
            "refs/sta",
        ] {
            assert!(!stash.is(name), "{name}");
        }
        let tags = RefName::from("refs/TAGS/");
        assert!(tags.starts("refs/tags/v1"));
        assert!(tags.starts("refs/Tags/v1"));
        assert!(!tags.starts("refs/tag"));
        assert!(!tags.starts("refs/tag\u{17F}/v1"));
        assert!(RefName::from("refs/Forge/snapshots/x").starts_with("refs/forge/"));
        assert!(!RefName::from("refs/forgery").starts_with("refs/forge/"));
        assert!(!RefName::from("refs/tag\u{17F}/v1").is_ascii());
        assert!(RefName::from("refs/TAGS/v1").is_ascii());
    }
}
