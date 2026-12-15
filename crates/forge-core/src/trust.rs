//! Factory-file trust (spec §8.6), decided.
//!
//! The files that decide what bots may do (see [`crate::config::is_guarded`]) apply only in a version you
//! trust: the one found when the factory was first loaded, one that matches
//! the factory's last commit, or one you confirmed. Any other change keeps
//! the trusted version in force and asks you, once per change.
//!
//! Reading the files, asking git and storing what was decided are the
//! daemon's; [`decide`] is the rule.

use crate::approval::TrustChange;
use crate::config::Found;
use crate::digest::{is_sha256_hex, sha256_hex};

str_enum!(
    /// How a version of a factory file came to be trusted.
    TrustSource {
        /// It was there when the factory was first loaded.
        FirstLoad => "first_load",
        /// It matches the factory's last commit.
        Commit => "commit",
        /// You confirmed it.
        You => "you",
    }
);

/// A guarded file's state on disk.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum DiskState {
    Deleted,
    /// Too big to read (over [`crate::config::MAX_GUARDED`]).
    TooBig,
    /// The SHA-256 of its bytes, as lowercase hex.
    Sha256(String),
}

impl DiskState {
    pub fn of(found: Option<&Found>) -> Self {
        match found {
            None => Self::Deleted,
            Some(Found::TooBig(_)) => Self::TooBig,
            Some(Found::Bytes(b)) => Self::Sha256(sha256_hex(b)),
        }
    }

    /// The state in one word: the hash, `deleted` or `too-big`.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Deleted => "deleted",
            Self::TooBig => "too-big",
            Self::Sha256(hex) => hex,
        }
    }

    /// The state [`Self::as_str`] wrote; `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "deleted" => Some(Self::Deleted),
            "too-big" => Some(Self::TooBig),
            hex if is_sha256_hex(hex) => Some(Self::Sha256(hex.into())),
            _ => None,
        }
    }
}

impl From<DiskState> for String {
    fn from(state: DiskState) -> Self {
        state.as_str().into()
    }
}

impl TryFrom<String> for DiskState {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("not a file state: {text:?}"))
    }
}

impl std::fmt::Display for DiskState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

/// What Forge knows about one guarded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryFile {
    pub path: String,
    /// The version in force, if any.
    pub trusted: Option<Version>,
    /// How the version in force (or its deletion) came to be trusted.
    pub source: Option<TrustSource>,
    /// A change you chose not to apply; it isn't asked about again.
    pub refused: Option<DiskState>,
}

/// A trusted version of a file: its bytes and their hash, which always
/// match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    sha256: String,
    content: Vec<u8>,
}

impl Version {
    pub fn new(content: Vec<u8>) -> Self {
        Self {
            sha256: sha256_hex(&content),
            content,
        }
    }

    /// A version as stored; refused unless the hash is its content's.
    pub fn stored(sha256: &str, content: Vec<u8>) -> Result<Self, String> {
        let version = Self::new(content);
        if version.sha256 != sha256 {
            return Err(format!(
                "the stored hash {sha256} isn't its content's ({})",
                version.sha256
            ));
        }
        Ok(version)
    }

    /// The SHA-256 of its content, as lowercase hex.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn content(&self) -> &[u8] {
        &self.content
    }

    pub fn state(&self) -> DiskState {
        DiskState::Sha256(self.sha256.clone())
    }
}

/// Whether the factory was checked before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// Never: what is there is what you registered.
    First,
    Again,
}

/// What the last commit holds at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Committed {
    /// No answer: not a repo, no commit yet, git failed, or not a plain
    /// file there (a link, a folder). Never a match.
    Unknown,
    /// The last commit has nothing there.
    Absent,
    /// The file's bytes in the last commit, as stored (no filters).
    Present(Vec<u8>),
}

/// What to do with one guarded path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Use it as it is on disk; nothing changed.
    Apply,
    /// Use it as it is on disk and trust that version.
    Trust(TrustSource),
    /// It's gone, as in the last commit: no version of it applies any more.
    Forget,
    /// Keep the trusted version (or none) in force.
    Hold(Hold),
}

/// Why a change is held, and what that asks of you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// A change nobody trusted: ask you about it.
    Ask(TrustChange),
    /// Too big to read, so it can't be applied at all: say so once.
    TooBig,
    /// You already refused this change: say nothing.
    Quiet,
}

/// Decide one path from what's on disk, what's trusted and what the last
/// commit holds.
pub fn decide(
    disk: Option<&Found>,
    known: Option<&FactoryFile>,
    head: &Committed,
    load: Load,
) -> Verdict {
    let matches_head = |bytes: &[u8]| matches!(head, Committed::Present(h) if h == bytes);
    let state = DiskState::of(disk);
    let trusted = known.and_then(|k| k.trusted.as_ref());
    match (disk, trusted) {
        (Some(Found::Bytes(b)), _) if load == Load::First => Verdict::Trust(if matches_head(b) {
            TrustSource::Commit
        } else {
            TrustSource::FirstLoad
        }),
        (None, None) => Verdict::Apply,
        (Some(Found::Bytes(_)), Some(t)) if t.state() == state => Verdict::Apply,
        (Some(Found::Bytes(b)), _) if matches_head(b) => Verdict::Trust(TrustSource::Commit),
        // A deletion applies by itself only when the last commit removed a
        // file that came from a commit: a file Forge or you trusted that
        // vanishes may be a way around a policy.
        (None, Some(_))
            if *head == Committed::Absent
                && known.and_then(|k| k.source) == Some(TrustSource::Commit) =>
        {
            Verdict::Forget
        }
        _ if known.and_then(|k| k.refused.as_ref()) == Some(&state) => Verdict::Hold(Hold::Quiet),
        (None, _) => Verdict::Hold(Hold::Ask(TrustChange::Deleted)),
        (Some(Found::TooBig(_)), _) => Verdict::Hold(Hold::TooBig),
        (Some(Found::Bytes(_)), None) => Verdict::Hold(Hold::Ask(TrustChange::New)),
        (Some(Found::Bytes(_)), Some(_)) => Verdict::Hold(Hold::Ask(TrustChange::Changed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MAX_GUARDED;

    fn bytes(text: &str) -> Found {
        Found::Bytes(text.as_bytes().to_vec())
    }

    fn known(text: &str, source: TrustSource) -> FactoryFile {
        FactoryFile {
            path: "p".into(),
            trusted: Some(Version::new(text.as_bytes().to_vec())),
            source: Some(source),
            refused: None,
        }
    }

    fn asks(change: TrustChange) -> Verdict {
        Verdict::Hold(Hold::Ask(change))
    }

    const QUIET: Verdict = Verdict::Hold(Hold::Quiet);

    #[test]
    fn a_change_nobody_trusted_is_held_and_asked() {
        let old = known("old", TrustSource::FirstLoad);
        let edited = bytes("new");
        let committed = Committed::Present(b"new".to_vec());
        let (changed, new, deleted) = (
            asks(TrustChange::Changed),
            asks(TrustChange::New),
            asks(TrustChange::Deleted),
        );
        for (disk, known, head, held, why) in [
            (
                Some(&edited),
                Some(&old),
                Committed::Unknown,
                changed,
                "not a repo",
            ),
            (
                Some(&edited),
                Some(&old),
                Committed::Absent,
                changed,
                "not committed",
            ),
            (
                Some(&edited),
                Some(&old),
                Committed::Present(b"old".to_vec()),
                changed,
                "edited, uncommitted",
            ),
            (Some(&edited), None, Committed::Absent, new, "a new file"),
            (
                Some(&edited),
                None,
                Committed::Unknown,
                new,
                "a new file, no repo",
            ),
            (
                None,
                Some(&old),
                Committed::Present(b"old".to_vec()),
                deleted,
                "deleted, still committed",
            ),
            (
                None,
                Some(&old),
                Committed::Absent,
                deleted,
                "deleted, never committed",
            ),
            (
                None,
                Some(&old),
                Committed::Unknown,
                deleted,
                "deleted, no repo",
            ),
            (
                Some(&Found::TooBig(MAX_GUARDED + 1)),
                Some(&old),
                committed.clone(),
                Verdict::Hold(Hold::TooBig),
                "too big to read",
            ),
        ] {
            assert_eq!(decide(disk, known, &head, Load::Again), held, "{why}");
        }
        let forge_trusted = known("old", TrustSource::You);
        assert_eq!(
            decide(None, Some(&forge_trusted), &Committed::Absent, Load::Again),
            deleted,
            "a file you trusted, gone with the last commit"
        );
        // A file that came from a commit is forgotten only when the last
        // commit removed it too.
        let committed_file = known("old", TrustSource::Commit);
        for (head, why) in [
            (
                Committed::Present(b"old".to_vec()),
                "still in the last commit",
            ),
            (Committed::Unknown, "no answer from git"),
        ] {
            assert_eq!(
                decide(None, Some(&committed_file), &head, Load::Again),
                deleted,
                "a committed file deleted, {why}"
            );
        }
    }

    #[test]
    fn a_change_you_refused_is_held_without_asking_again() {
        let mut old = known("old", TrustSource::Commit);
        old.refused = Some(DiskState::of(Some(&bytes("new"))));
        assert_eq!(
            decide(
                Some(&bytes("new")),
                Some(&old),
                &Committed::Absent,
                Load::Again
            ),
            QUIET
        );
        assert_eq!(
            decide(
                Some(&bytes("newer")),
                Some(&old),
                &Committed::Absent,
                Load::Again
            ),
            asks(TrustChange::Changed),
            "another change asks again"
        );
        let mut deletion = known("old", TrustSource::You);
        deletion.refused = Some(DiskState::Deleted);
        assert_eq!(
            decide(None, Some(&deletion), &Committed::Absent, Load::Again),
            QUIET
        );
        let refused_new = FactoryFile {
            path: "p".into(),
            trusted: None,
            source: None,
            refused: Some(DiskState::of(Some(&bytes("new")))),
        };
        assert_eq!(
            decide(
                Some(&bytes("new")),
                Some(&refused_new),
                &Committed::Unknown,
                Load::Again
            ),
            QUIET
        );
        let mut too_big = known("old", TrustSource::Commit);
        too_big.refused = Some(DiskState::TooBig);
        assert_eq!(
            decide(
                Some(&Found::TooBig(MAX_GUARDED + 1)),
                Some(&too_big),
                &Committed::Unknown,
                Load::Again
            ),
            QUIET,
            "a file too big to read is said once"
        );
    }

    #[test]
    fn trusted_and_committed_versions_apply() {
        let old = known("old", TrustSource::FirstLoad);
        assert_eq!(
            decide(
                Some(&bytes("old")),
                Some(&old),
                &Committed::Unknown,
                Load::Again
            ),
            Verdict::Apply
        );
        assert_eq!(
            decide(
                Some(&bytes("new")),
                Some(&old),
                &Committed::Present(b"new".to_vec()),
                Load::Again
            ),
            Verdict::Trust(TrustSource::Commit)
        );
        assert_eq!(
            decide(
                Some(&bytes("new")),
                None,
                &Committed::Present(b"new".to_vec()),
                Load::Again
            ),
            Verdict::Trust(TrustSource::Commit),
            "a new file in the last commit"
        );
        assert_eq!(
            decide(
                None,
                Some(&known("old", TrustSource::Commit)),
                &Committed::Absent,
                Load::Again
            ),
            Verdict::Forget,
            "deleted by the last commit"
        );
        assert_eq!(
            decide(None, None, &Committed::Unknown, Load::Again),
            Verdict::Apply
        );
    }

    #[test]
    fn the_first_load_trusts_what_you_registered() {
        assert_eq!(
            decide(Some(&bytes("a")), None, &Committed::Unknown, Load::First),
            Verdict::Trust(TrustSource::FirstLoad)
        );
        assert_eq!(
            decide(
                Some(&bytes("a")),
                None,
                &Committed::Present(b"a".to_vec()),
                Load::First
            ),
            Verdict::Trust(TrustSource::Commit)
        );
        assert_eq!(
            decide(
                Some(&Found::TooBig(MAX_GUARDED + 1)),
                None,
                &Committed::Unknown,
                Load::First
            ),
            Verdict::Hold(Hold::TooBig),
            "never a file too big to read"
        );
    }

    #[test]
    fn a_state_reads_back_as_written_and_nothing_else_reads() {
        for state in [
            DiskState::Deleted,
            DiskState::TooBig,
            DiskState::of(Some(&bytes("a"))),
        ] {
            assert_eq!(DiskState::parse(state.as_str()), Some(state.clone()));
            let json = serde_json::to_string(&state).expect("serialize");
            assert_eq!(serde_json::from_str::<DiskState>(&json).ok(), Some(state));
        }
        for not in ["", "Deleted", "too_big", "abc", &"A".repeat(64)] {
            assert_eq!(DiskState::parse(not), None, "{not}");
            assert!(
                serde_json::from_str::<DiskState>(&format!("{not:?}")).is_err(),
                "{not}"
            );
        }
    }

    #[test]
    fn a_stored_version_must_be_its_contents() {
        let v = Version::new(b"a".to_vec());
        assert_eq!(Version::stored(v.sha256(), b"a".to_vec()), Ok(v.clone()));
        Version::stored(v.sha256(), b"b".to_vec()).expect_err("another content");
        Version::stored("deleted", Vec::new()).expect_err("not a hash");
    }
}
