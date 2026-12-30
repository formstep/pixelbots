//! How a card's branch comes into the branch it goes back to (spec §7.1):
//! the merge, made as objects alone so that no file and no branch changes
//! ([`merged`], [`write`]); the merge the other way, whose conflicts a bot
//! solves in the card's copy ([`begin`], [`unsolved`], [`quit`]); and the one
//! move of your branch, with your checkout's files ([`bring_in`]).
//!
//! No force, no hook, no filter and no merge driver: `env` must come from
//! [`super::safe_env`]. When any of this is done, and what comes of it, is
//! `copies::arriving`'s.

use super::{copying, git, git_input, git_most, git_raw, output, step};
use forge_core::arrival::Clash;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What merging one commit into another comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// The tree of both, written.
    Fits { tree: String },
    /// They change these files in ways that don't go together.
    Conflicts(Vec<String>),
}

/// Merge the commits `ours` and `theirs`, writing objects only.
pub async fn merged(
    dir: &Path,
    env: &[(String, String)],
    ours: &str,
    theirs: &str,
) -> Result<Merged, String> {
    let args = [
        "merge-tree",
        "--write-tree",
        "-z",
        "--no-messages",
        ours,
        theirs,
    ];
    let out = output(dir, env, &args).await?;
    // 1 says there are conflicts; anything above, that it couldn't merge.
    let conflicts = match out.status.code() {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(super::failed(&args, &out)),
    };
    let end = out.stdout.iter().position(|b| *b == 0);
    let (tree, listed) = out.stdout.split_at(end.unwrap_or(out.stdout.len()));
    if tree.is_empty() {
        return Err("git merged into no tree".into());
    }
    Ok(if conflicts {
        let mut files = conflicting(listed);
        files.retain(|_, sides| !sides.is_an_old_name());
        Merged::Conflicts(files.into_keys().collect())
    } else {
        let tree = String::from_utf8_lossy(tree).trim().to_string();
        Merged::Fits { tree }
    })
}

/// What Git keeps of a file that conflicts until it's added.
#[derive(Debug, Default)]
struct Sides {
    /// Whose versions there are: `1` the one both began with, `2` that of
    /// the branch that's merged into, `3` that of the one that's merged.
    stages: String,
    /// It's a submodule, whose commit no file has.
    module: bool,
}

impl Sides {
    /// Whether both sides moved it: what conflicts is at its new names.
    fn is_an_old_name(&self) -> bool {
        self.stages == "1"
    }

    /// What your branch did to it and the card's, which yours is merged
    /// into.
    fn clash(&self) -> Clash {
        match self.stages.as_str() {
            "23" | "123" => Clash::BothChanged,
            "12" => Clash::YoursDeleted,
            "13" => Clash::CardDeleted,
            _ => Clash::Names,
        }
    }
}

/// The files that conflict, by their path, as Git lists them: for each
/// version `<mode> <id> <stage>\t<path>` and a NUL.
fn conflicting(listed: &[u8]) -> BTreeMap<String, Sides> {
    let mut files: BTreeMap<String, Sides> = BTreeMap::new();
    for entry in listed.split(|b| *b == 0) {
        let entry = String::from_utf8_lossy(entry);
        let Some((version, path)) = entry.split_once('\t') else {
            continue;
        };
        let sides = files.entry(path.to_string()).or_default();
        sides.stages.extend(version.chars().last());
        sides.module |= version.starts_with("160000 ");
    }
    files
}

/// Write the commit that merges `theirs` into `ours` as `tree`: Forge's,
/// saying `message`.
pub async fn write(
    dir: &Path,
    env: &[(String, String)],
    tree: &str,
    (ours, theirs): (&str, &str),
    message: &str,
) -> Result<String, String> {
    let said = step::Said {
        bot: "forge",
        message,
    };
    step::write(dir, env, tree, &[ours, theirs], said).await
}

/// Begin to merge the commit `theirs` into the branch the worktree `top` is
/// on, and leave it there with both sides marked in the files they conflict
/// in. Nothing is committed.
pub async fn begin(top: &Path, env: &[(String, String)], theirs: &str) -> Result<(), String> {
    // Git merges for somebody it knows only, also where it commits nothing.
    let args = [
        "-c",
        "user.name=Forge",
        "-c",
        "user.email=forge@localhost",
        "merge",
        "--quiet",
        "--no-commit",
        "--no-ff",
        theirs,
    ];
    let out = output(top, env, &args).await?;
    // It ends with 1 on conflicts, as on much else.
    if under_way(top, env).await.as_deref() == Some(theirs) {
        return Ok(());
    }
    Err(super::failed(&args, &out))
}

/// The commit whose merge in the worktree `top` isn't finished.
pub async fn under_way(top: &Path, env: &[(String, String)]) -> Option<String> {
    let head = ["rev-parse", "-q", "--verify", "MERGE_HEAD"];
    git(top, env, &head).await.ok()
}

/// Have the worktree `top` forget the merge under way, its files as they
/// are.
pub async fn quit(top: &Path, env: &[(String, String)]) -> Result<(), String> {
    git(top, env, &["merge", "--quit"]).await.map(drop)
}

/// A retry restores the whole copy, including its index, and removes new
/// files. Conflict marks alone can't tell whether any of that work changed.
pub async fn untouched(
    top: &Path,
    env: &[(String, String)],
    open: &[Unsolved],
) -> Result<bool, String> {
    // A diff normalizes line endings. Compare marked files byte for byte
    // too. For an undecided file, unsolved already made that comparison.
    for file in open {
        match file.why {
            Unsure::Marked if is_as_left(top, env, &file.path).await? => {}
            Unsure::Undecided(_) => {}
            _ => return Ok(false),
        }
    }
    // AUTO_MERGE holds the tree Git wrote, including the original marks.
    // In the index only, unmerged entries (U) are expected to differ.
    for cached in [false, true] {
        let mut args = vec![
            "diff",
            "--quiet",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
        ];
        if cached {
            args.extend(["--cached", "--diff-filter=u"]);
        }
        args.extend(["--end-of-options", "AUTO_MERGE", "--"]);
        let out = output(top, env, &args).await?;
        match out.status.code() {
            Some(0) => {}
            Some(1) => return Ok(false),
            _ => return Err(super::failed(&args, &out)),
        }
    }
    let others = ["ls-files", "--others", "--exclude-standard", "-z"];
    Ok(git_most(top, env, &others, 0).await?.is_some())
}

/// The most of a file that's looked through for marks, in MiB.
pub const MOST_READ_MIB: u64 = 16;
const MOST_READ: u64 = MOST_READ_MIB << 20;

/// A file of a merge that doesn't count as solved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsolved {
    pub path: String,
    pub why: Unsure,
}

/// Why a file doesn't count as solved: a commit of it could keep the marks
/// of a conflict, or lose what one side did without a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsure {
    /// Both sides are marked in it.
    Marked,
    /// It's longer than [`MOST_READ_MIB`], with no marks up to there.
    TooLong,
    /// It can't be read, for this reason.
    Unreadable(std::io::ErrorKind),
    /// Its [`MARK_SIZE`] says no length, so marks can't be told from text.
    NoMarkSize,
    /// Nothing is marked in it, it's as the merge left it, and nobody added
    /// it to the index.
    Undecided(Clash),
}

/// The files of the merge under way in `top` that aren't solved, as far as
/// Forge can tell, by their paths in order.
pub async fn unsolved(top: &Path, env: &[(String, String)]) -> Result<Vec<Unsolved>, String> {
    // Those the merge left unmerged; `resolve-undo` has them once added.
    let unmerged = conflicting(&git_raw(top, env, &["ls-files", "--unmerged", "-z"]).await?);
    let added = conflicting(&git_raw(top, env, &["ls-files", "--resolve-undo", "-z"]).await?);
    let paths = unmerged.keys().chain(added.keys()).cloned();
    let paths: BTreeSet<String> = paths.collect();
    let sizes = mark_sizes(top, env, &paths).await?;
    let (at, theirs) = (top.to_path_buf(), under_way(top, env).await);
    let look = move || -> Vec<(String, Option<Unsure>)> {
        let looked = paths.into_iter().zip(sizes).map(|(path, size)| {
            let theirs = theirs.as_deref();
            let why = unsure(&at.join(&path), Marks { size, theirs });
            (path, why)
        });
        looked.collect()
    };
    let looked = tokio::task::spawn_blocking(look).await;
    let looked = looked.map_err(|e| format!("its files can't be looked through: {e}"))?;
    let mut unsolved = Vec::new();
    for (path, mut why) in looked {
        if why.is_none()
            && let Some(sides) = unmerged.get(&path)
            && !sides.is_an_old_name()
            && (sides.module || is_as_left(top, env, &path).await?)
        {
            why = Some(Unsure::Undecided(sides.clash()));
        }
        unsolved.extend(why.map(|why| Unsolved { path, why }));
    }
    Ok(unsolved)
}

/// Whether the file `path` in `top` is what the merge under way wrote there.
/// One that's gone isn't.
async fn is_as_left(top: &Path, env: &[(String, String)], path: &str) -> Result<bool, String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    use tokio::io::AsyncReadExt;
    let at = top.join(path);
    let read = async {
        let kind = tokio::fs::symlink_metadata(&at).await?.file_type();
        if kind.is_symlink() {
            let to = tokio::fs::read_link(&at).await?;
            return Ok(Some(to.into_os_string().into_vec()));
        }
        if !kind.is_file() {
            return Ok(None);
        }
        let file = tokio::fs::File::open(&at).await?;
        let mut text = Vec::new();
        file.take(MOST_READ + 1).read_to_end(&mut text).await?;
        Ok::<_, std::io::Error>(Some(text))
    };
    let now = match read.await {
        Ok(Some(now)) => now,
        Ok(None) => return Ok(false),
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => return Ok(false),
        Err(e) => return Err(format!("{path} can't be read: {e}")),
    };
    if now.len() as u64 > MOST_READ {
        return Err(format!("{path} is longer than {MOST_READ_MIB} MiB"));
    }
    // Git keeps the tree of what it wrote, and `--filters` gives a file's
    // text as it wrote it, line ends too.
    let left = format!("AUTO_MERGE:{path}");
    let left = ["cat-file", "--filters", &left];
    let left = git_most(top, env, &left, now.len()).await?;
    Ok(left.is_some_and(|left| left == now))
}

/// The attribute a repository sets the length of a file's marks with.
pub const MARK_SIZE: &str = "conflict-marker-size";
/// How long Git makes them where it isn't set.
const USUAL_MARK_SIZE: usize = 7;

/// How long the marks are that Git makes in each of `paths`, in their
/// order; `None` for one whose attribute says no length.
async fn mark_sizes(
    top: &Path,
    env: &[(String, String)],
    paths: &BTreeSet<String>,
) -> Result<Vec<Option<usize>>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let asked: String = paths.iter().flat_map(|path| [path, "\0"]).collect();
    let args = ["check-attr", "--stdin", "-z", MARK_SIZE];
    let said = git_input(top, env, &args, &asked).await?;
    // `<path>\0<attribute>\0<value>\0`, for each.
    let fields: Vec<&str> = said.split('\0').collect();
    let sizes: Vec<_> = fields
        .chunks_exact(3)
        .map(|entry| mark_size(entry[2]))
        .collect();
    if sizes.len() != paths.len() {
        return Err("git didn't say how long the marks of each file are".into());
    }
    Ok(sizes)
}

/// The length that the value `said` of [`MARK_SIZE`] stands for. Versions of
/// Git differ on what isn't a number.
fn mark_size(said: &str) -> Option<usize> {
    if matches!(said, "unspecified" | "set" | "unset") {
        return Some(USUAL_MARK_SIZE);
    }
    let size: i32 = said.parse().ok()?;
    let size = usize::try_from(size).unwrap_or(0);
    Some(if size == 0 { USUAL_MARK_SIZE } else { size })
}

/// What the marks of a conflict look like in one file.
#[derive(Debug, Clone, Copy)]
struct Marks<'a> {
    /// How long they are, if that can be told.
    size: Option<usize>,
    /// The commit that's merged, which [`begin`] has Git name in them.
    theirs: Option<&'a str>,
}

impl Marks<'_> {
    /// Whether a line of `text` begins a side and one ends it.
    ///
    /// Marks that name what this merge names count at any length: Git makes
    /// them longer in a file that was moved, and the merge itself may have
    /// brought another length than the one they were made with.
    fn are_in(self, text: &[u8]) -> bool {
        let has = |mark: u8, name: Option<&str>| {
            text.split(|b| *b == b'\n').any(|line| {
                let size = line.iter().take_while(|b| **b == mark).count();
                let Some(named) = line[size..].strip_prefix(b" ") else {
                    return false;
                };
                let named = name.is_some_and(|name| named.starts_with(name.as_bytes()));
                size > 0 && (named || self.size == Some(size))
            })
        };
        has(b'<', Some("HEAD")) && has(b'>', self.theirs)
    }
}

/// Why the file at `path` may have the marks of a conflict in it, if it may.
/// What's gone or no file any more has none, and a link isn't followed.
fn unsure(path: &Path, marks: Marks<'_>) -> Option<Unsure> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    use std::io::Read;
    let read = || -> std::io::Result<Option<Vec<u8>>> {
        if !path.symlink_metadata()?.is_file() {
            return Ok(None);
        }
        let mut text = Vec::new();
        // One more than is looked through, which says that there's more.
        let file = std::fs::File::open(path)?;
        file.take(MOST_READ + 1).read_to_end(&mut text)?;
        Ok(Some(text))
    };
    let text = match read() {
        Ok(text) => text?,
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => return None,
        Err(e) => return Some(Unsure::Unreadable(e.kind())),
    };
    if marks.are_in(&text) {
        return Some(Unsure::Marked);
    }
    if text.len() as u64 > MOST_READ {
        return Some(Unsure::TooLong);
    }
    marks.size.is_none().then_some(Unsure::NoMarkSize)
}

/// One move of a branch: from the commit it was merged at to the merge.
#[derive(Debug, Clone, Copy)]
pub struct Move<'a> {
    /// The branch, by its short name.
    pub branch: &'a str,
    pub from: &'a str,
    pub to: &'a str,
}

/// Why a branch didn't move. Nothing has changed then, but for
/// [`NotIn::Stays`], and [`NotIn::Unread`] can't tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotIn {
    /// It isn't where it was merged at any more.
    Moved,
    /// It's gone.
    Gone,
    /// These files of yours are in the way.
    InTheWay(Vec<String>),
    /// Git wouldn't, and why.
    Refused(String),
    /// Git wouldn't change the files of the checkout `on_it`, and why, nor
    /// move the branch back: it has the merge.
    Stays { on_it: PathBuf, why: String },
    /// Git wouldn't move it, or move it back, nor say where it is now, and
    /// why.
    Unread(String),
}

impl NotIn {
    /// Of a branch that was `found` where it has nothing of the work.
    fn elsewhere(found: Result<Option<copying::Branch>, String>) -> Self {
        match found {
            Ok(Some(_)) => Self::Moved,
            Ok(None) => Self::Gone,
            Err(why) => Self::Unread(why),
        }
    }
}

/// Move the branch as `step` says, if it's still at `step.from`, and with it
/// the files of the checkout `on_it`, which is on that branch. One that has
/// moved there already, by a forged that was stopped then, has its files
/// brought along as far as they aren't.
pub async fn bring_in(
    dir: &Path,
    env: &[(String, String)],
    on_it: Option<&Path>,
    step: Move<'_>,
) -> Result<(), NotIn> {
    let refused = NotIn::Refused;
    let found = copying::branch(dir, env, step.branch).await;
    let at = found.map_err(refused)?.ok_or(NotIn::Gone)?.tip;
    let to_there = [step.from, step.to];
    if at == step.to {
        let Some(files) = on_it else {
            return Ok(());
        };
        // The git that forged had started may be at it still.
        index_is_free(files, env).await.map_err(refused)?;
        return along(files, env, to_there).await.map_err(refused);
    }
    if at != step.from {
        return Err(NotIn::Moved);
    }
    if let Some(files) = on_it {
        let yours = in_the_way(files, env, step.from, step.to).await;
        let yours = yours.map_err(refused)?;
        if !yours.is_empty() {
            return Err(NotIn::InTheWay(yours));
        }
        // A file that was only touched isn't one you changed.
        let _ = git(files, env, &["update-index", "-q", "--refresh"]).await;
        let [from, to] = to_there;
        let would = ["read-tree", "-n", "-m", "-u", from, to];
        git(files, env, &would).await.map_err(refused)?;
    }
    // The branch first: git moves it only from `from`, whoever else moves
    // it now. A forged stopped after this brings the files along as it
    // starts, above.
    let full = format!("refs/heads/{}", step.branch);
    let message = "forge: a card's work comes in";
    let moves = ["update-ref", "-m", message, &full, step.to, step.from];
    if let Err(why) = git(dir, env, &moves).await {
        let now = copying::branch(dir, env, step.branch).await;
        return Err(match now {
            Ok(Some(now)) if now.tip == step.from => refused(why),
            now => NotIn::elsewhere(now),
        });
    }
    if let Some(files) = on_it
        && let Err(why) = along(files, env, to_there).await
    {
        // You changed one in that moment.
        let message = "forge: a card's work didn't come in";
        let back = ["update-ref", "-m", message, &full, step.from, step.to];
        let Err(e) = git(dir, env, &back).await else {
            return Err(NotIn::Refused(why));
        };
        // Git also refuses because you moved or deleted it in that moment.
        return Err(
            match copying::contains(dir, env, step.branch, step.to).await {
                Ok(true) => NotIn::Stays {
                    on_it: files.to_path_buf(),
                    why: format!("{why}\n{e}"),
                },
                Ok(false) => NotIn::elsewhere(copying::branch(dir, env, step.branch).await),
                Err(why) => NotIn::Unread(why),
            },
        );
    }
    Ok(())
}

/// How long another git may take with the index of a checkout before it's
/// tried anyway: a git that was killed leaves its lock for good.
const INDEX_FREE_WITHIN: Duration = Duration::from_secs(10);

/// Wait until no git holds the index of the checkout `files`, for at most
/// [`INDEX_FREE_WITHIN`]. Git says what's wrong if one still does then.
async fn index_is_free(files: &Path, env: &[(String, String)]) -> Result<(), String> {
    let lock = ["rev-parse", "--git-path", "index.lock"];
    let lock = files.join(git(files, env, &lock).await?);
    let free = async {
        while lock.symlink_metadata().is_ok() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let _ = tokio::time::timeout(INDEX_FREE_WITHIN, free).await;
    Ok(())
}

/// Bring the files and index of the checkout `files` along from the first
/// commit to the second, over nothing that isn't as either has it.
async fn along(
    files: &Path,
    env: &[(String, String)],
    [from, to]: [&str; 2],
) -> Result<(), String> {
    let args = ["read-tree", "-m", "-u", from, to];
    git(files, env, &args).await.map(drop)
}

/// The files of yours in the checkout `files` that a change from commit
/// `from` to commit `to` would write over: changed and not committed, or
/// there without Git tracking them, ignored ones too.
pub async fn in_the_way(
    files: &Path,
    env: &[(String, String)],
    from: &str,
    to: &str,
) -> Result<Vec<String>, String> {
    let changes = step::changed(files, env, from, to).await?;
    yours_among(files, env, &changes.into_iter().collect()).await
}

/// The files of yours in the checkout `files` that a change of the paths
/// `changes` would write over.
pub async fn yours_among(
    files: &Path,
    env: &[(String, String)],
    changes: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let folders: HashSet<&str> = changes.iter().flat_map(|path| above(path)).collect();
    let mut yours: Vec<String> = copying::uncommitted(files, env).await?;
    // One below a file that comes is in the way too, and so is one in place
    // of the folder of one.
    yours.retain(|path| {
        changes.contains(path)
            || folders.contains(path.as_str())
            || above(path).any(|folder| changes.contains(folder))
    });
    for path in changes {
        // What Git ignores is in no list of what you changed.
        let there = files.join(path).symlink_metadata().is_ok();
        if there && !yours.contains(path) && !copying::tracks(files, env, path).await? {
            yours.push(path.clone());
        }
    }
    yours.sort();
    Ok(yours)
}

/// The folders above `path`, a path as Git names one.
fn above(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(at, _)| &path[..at])
}

#[cfg(test)]
mod tests;
