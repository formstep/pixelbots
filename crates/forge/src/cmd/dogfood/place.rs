//! Where the Forge that develops this repository is kept: `.dogfood/` at
//! the top of your clone, with
//!
//! - `forge/`, the checkout its bots work in: a worktree of your clone, on a
//!   branch of its own, so your checkout stays as you left it;
//! - `home/`, its data: board, chats, logs and the copies cards work in;
//! - `bin/`, the build that runs. It changes only when you install one, so
//!   nothing the bots do reaches the Forge they run in;
//! - `target/`, what's compiled for that.
//!
//! Nothing here reads or changes your own Forge: every program started here
//! is told to use these folders and to leave your login item alone.

use anyhow::{Context, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The folder, at the top of the clone.
const FOLDER: &str = ".dogfood";

/// The branch its bots' work comes into, unless its checkout is on another.
/// Not `dogfood`: Git can't have that beside a `dogfood/…`.
const BRANCH: &str = "dogfood-run";

/// The factory in the repository's `forge/` (ADR 36), and the name its
/// folder with the code is linked by.
const FACTORY: &str = "forge-dev";
const CODE: &str = "forge";

/// How long a Unix socket's path may be, on macOS the shortest.
const SOCKET_FITS: usize = 103;

pub struct Place {
    /// Your clone: the checkout that has its `.git` folder.
    clone: PathBuf,
}

impl Place {
    /// The place for the clone of Pixelbots that `here` is in, from any folder
    /// and any worktree of it.
    pub fn of(here: &Path) -> anyhow::Result<Self> {
        const NOT_HERE: &str = "`pixelbots dogfood` works only inside the Pixelbots repository; \
                                go to your clone of it and try again";
        let mut asked = Command::new("git");
        asked
            .current_dir(here)
            .args(["rev-parse", "--path-format=absolute", "--git-common-dir"]);
        let common = said(&mut asked).ok().context(NOT_HERE)?;
        let clone = Path::new(&common)
            .parent()
            .filter(|_| common.ends_with("/.git"))
            .context(NOT_HERE)?;
        let is_forge = ["crates/forged/Cargo.toml", "forge/forge.toml"]
            .iter()
            .all(|file| clone.join(file).is_file());
        if !is_forge {
            bail!(NOT_HERE);
        }
        let clone = clone.to_path_buf();
        Ok(Self { clone })
    }

    fn folder(&self) -> PathBuf {
        self.clone.join(FOLDER)
    }

    fn code(&self) -> PathBuf {
        self.folder().join(CODE)
    }

    fn home(&self) -> PathBuf {
        self.folder().join("home")
    }

    fn bin(&self) -> PathBuf {
        self.folder().join("bin")
    }

    /// Which commit the build that runs was made of.
    fn installed(&self) -> PathBuf {
        self.bin().join("commit")
    }

    /// Whether it's all there: the last thing made is the data.
    pub fn is_made(&self) -> bool {
        self.bin().join("forge").is_file() && self.home().join("factories").join(FACTORY).is_dir()
    }

    /// `program`, told to use this place's Pixelbots and never yours. Its bots
    /// run in Claude Code, also when this terminal is set up for trying Pixelbots
    /// with the fake one, which would answer on their real cards.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.code())
            .env("FORGE_HOME", self.home())
            .env("FORGE_NO_LAUNCHD", "1")
            .env("FORGE_FACTORY", FACTORY)
            .env_remove("FORGE_CLAUDE");
        command
    }

    /// Its pixelbots, to give a command.
    pub fn forge(&self) -> Command {
        self.command(self.bin().join("forge"))
    }

    /// Make what's missing of it. What an earlier try got done stays.
    pub fn make(&self) -> anyhow::Result<()> {
        let socket = self.home().join(forge_proto::paths::SOCKET_FILE);
        if socket.as_os_str().len() > SOCKET_FITS {
            bail!(
                "{} is too long a path for forged's socket; clone Pixelbots into a folder nearer \
                 the top",
                socket.display()
            );
        }
        println!(
            "making the Pixelbots that develops this repository, in {}",
            self.folder().display()
        );
        self.check_out()?;
        self.install(false)?;
        let code = self.code();
        done(
            self.forge()
                .args(["factory", "register"])
                .arg(code.join("forge")),
        )?;
        done(self.forge().args(["folder", "link", CODE]).arg(code))?;
        done(
            self.forge()
                .args(["project", "change", FACTORY, "--folder", CODE]),
        )
    }

    /// The checkout, in a folder that Git takes no notice of.
    fn check_out(&self) -> anyhow::Result<()> {
        let folder = self.folder();
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(folder.join(".gitignore"), "*\n"))
            .with_context(|| format!("can't make {}", folder.display()))?;
        if self.code().join(".git").exists() {
            return Ok(());
        }
        let git = || {
            let mut git = Command::new("git");
            git.current_dir(&self.clone);
            git
        };
        let branch = format!("refs/heads/{BRANCH}");
        let known = said(git().args(["rev-parse", "--verify", "--quiet", &branch])).is_ok();
        let mut add = git();
        add.args(["worktree", "add"]);
        if known {
            done(add.arg(self.code()).arg(BRANCH))
        } else {
            done(add.args(["-b", BRANCH]).arg(self.code()))
        }
    }

    /// Build the commit its checkout is at and run that from now on, or go
    /// back to the build before. Runs are suspended for it and go on.
    pub fn install(&self, back: bool) -> anyhow::Result<()> {
        // Unknown while it's under way, and after going back: you aren't
        // asked to install again what you just left.
        let commit = (!back).then(|| self.commit_to_build()).transpose()?;
        match std::fs::remove_file(self.installed()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        let mut script = self.command(self.code().join("scripts/install.sh"));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::env::split_paths(&path).chain([self.bin()]);
        script
            // Apart from the checkout's own `target/`, where bots write.
            .env("CARGO_TARGET_DIR", self.folder().join("target"))
            .env("FORGE_BIN", self.bin())
            // The script says to add a folder that isn't on it.
            .env("PATH", std::env::join_paths(paths)?)
            .args(back.then_some("--back"));
        done(&mut script)?;
        if let Some(commit) = commit {
            std::fs::write(self.installed(), commit)?;
        }
        Ok(())
    }

    /// The commit its checkout is at, if that's all there is to build.
    fn commit_to_build(&self) -> anyhow::Result<String> {
        let changed = said(
            self.git()
                .args(["status", "--porcelain", "--untracked-files=no"]),
        )?;
        if !changed.is_empty() {
            bail!(
                "{} has changes that aren't committed, so what's built would be no commit",
                self.code().display()
            );
        }
        said(self.git().args(["rev-parse", "HEAD"]))
    }

    /// What came into its checkout since the build that runs, if that's
    /// anything and it's known.
    pub fn not_installed(&self) -> Option<String> {
        let installed = std::fs::read_to_string(self.installed()).ok()?;
        let range = format!("{}..HEAD", installed.trim());
        let count = said(self.git().args(["rev-list", "--count", &range, "--"])).ok()?;
        match count.as_str() {
            "0" => None,
            "1" => Some("1 commit came in since the build that runs".into()),
            more => Some(format!("{more} commits came in since the build that runs")),
        }
    }

    fn git(&self) -> Command {
        let mut git = Command::new("git");
        git.current_dir(self.code());
        git
    }
}

/// Run `command` with its words shown as they come; an error if it fails.
fn done(command: &mut Command) -> anyhow::Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .with_context(|| format!("can't start {name}"))?;
    if !status.success() {
        bail!("{name} failed, so nothing after it was done");
    }
    Ok(())
}

/// What `command` prints, without the line's end.
fn said(command: &mut Command) -> anyhow::Result<String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let out = command
        .stderr(Stdio::null())
        .output()
        .with_context(|| format!("can't start {name}"))?;
    if !out.status.success() {
        bail!("{name} failed");
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_testkit::write;

    /// `git` in `dir`, by nobody in particular.
    fn git(dir: &Path, words: &[&str]) {
        let mut git = Command::new("git");
        git.current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
        done(git.args(words).stdout(Stdio::null()).stderr(Stdio::null())).expect("git");
    }

    /// A clone with what Pixelbots’ has, in a folder of its own.
    fn clone_of(files: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("a folder");
        let clone = dir.path().canonicalize().expect("real").join("forge");
        for file in files {
            write(&clone, file, "");
        }
        git(&clone, &["init", "-q", "-b", "main"]);
        git(&clone, &["add", "."]);
        git(&clone, &["commit", "-q", "-m", "one"]);
        (dir, clone)
    }

    const FORGES: [&str; 2] = ["crates/forged/Cargo.toml", "forge/forge.toml"];

    #[test]
    fn its_the_clones_from_any_folder_and_worktree_of_it() {
        let (_dir, clone) = clone_of(&FORGES);
        git(&clone, &["worktree", "add", "-q", "../elsewhere"]);
        for here in ["", "crates/forged", "../elsewhere/forge"] {
            let place = Place::of(&clone.join(here)).expect(here);
            assert_eq!(place.clone, clone, "{here}");
        }
    }

    #[test]
    fn refuses_a_folder_that_isnt_in_a_clone_of_forge() {
        let (dir, shop) = clone_of(&["Cargo.toml"]);
        let (_half, half) = clone_of(&FORGES[..1]);
        for here in [dir.path(), &shop, &half] {
            // All of it: what git said about it helps nobody.
            let why = format!("{:#}", Place::of(here).err().expect("refused"));
            assert!(
                why.starts_with("`pixelbots dogfood` works only inside"),
                "{why}"
            );
            assert!(why.ends_with("try again"), "{why}");
        }
    }

    /// Whatever your own terminal says: your Pixelbots’ data and login item
    /// are never what a command here reaches.
    #[test]
    fn every_program_is_told_to_leave_your_forge_alone() {
        let clone = PathBuf::from("/code/forge");
        let forge = Place { clone }.forge();
        assert_eq!(forge.get_program(), "/code/forge/.dogfood/bin/forge");
        let told: Vec<_> = forge
            .get_envs()
            .map(|(name, value)| (name.to_str(), value.and_then(|v| v.to_str())))
            .collect();
        for (name, value) in [
            ("FORGE_HOME", Some("/code/forge/.dogfood/home")),
            ("FORGE_NO_LAUNCHD", Some("1")),
            ("FORGE_FACTORY", Some("forge-dev")),
            ("FORGE_CLAUDE", None),
        ] {
            assert!(told.contains(&(Some(name), value)), "{name}: {told:?}");
        }
    }

    #[test]
    fn its_checkout_is_a_worktree_on_its_own_branch_that_git_takes_no_notice_of() {
        let (_dir, clone) = clone_of(&FORGES);
        git(&clone, &["branch", "dogfood/card-1"]);
        let place = Place::of(&clone).expect("a clone");
        place.check_out().expect("made");
        // Again, as after a build that failed.
        place.check_out().expect("there");
        let on = |dir: &Path| {
            let mut git = Command::new("git");
            said(git.current_dir(dir).args(["branch", "--show-current"])).expect("a branch")
        };
        assert_eq!(
            (on(&clone), on(&place.code())),
            ("main".into(), BRANCH.into())
        );
        let mut status = Command::new("git");
        status.current_dir(&clone).args(["status", "--porcelain"]);
        assert_eq!(said(&mut status).expect("status"), "");
        // A branch that's there already is gone on with.
        git(&clone, &["worktree", "remove", ".dogfood/forge"]);
        place.check_out().expect("made again");
        assert_eq!(on(&place.code()), BRANCH);
    }

    #[test]
    fn only_a_commit_is_built() {
        let (_dir, clone) = clone_of(&FORGES);
        let place = Place::of(&clone).expect("a clone");
        place.check_out().expect("made");
        write(&place.code(), "notes.txt", "a file git doesn't have");
        assert_eq!(place.commit_to_build().expect("a commit").len(), 40);
        write(&place.code(), FORGES[0], "changed");
        let why = place.commit_to_build().expect_err("refused").to_string();
        assert!(why.contains("changes that aren't committed"), "{why}");
        // Refused before anything is built or stopped.
        assert!(place.install(false).is_err());
        assert!(!place.folder().join("target").exists());
    }

    #[test]
    fn it_says_what_came_in_since_the_build_that_runs() {
        let (_dir, clone) = clone_of(&FORGES);
        let place = Place::of(&clone).expect("a clone");
        place.check_out().expect("made");
        assert_eq!(place.not_installed(), None, "no build is known");
        write(
            &place.bin(),
            "commit",
            &place.commit_to_build().expect("one"),
        );
        assert_eq!(place.not_installed(), None);
        for said in ["1 commit came in", "2 commits came in"] {
            git(
                &place.code(),
                &["commit", "-q", "--allow-empty", "-m", "more"],
            );
            let newer = place.not_installed().expect("newer");
            assert!(newer.starts_with(said), "{newer}");
        }
    }

    #[test]
    fn refuses_a_folder_too_deep_for_forgeds_socket() {
        let clone = PathBuf::from(format!("/{}/forge", "deep".repeat(20)));
        let why = Place { clone }.make().expect_err("refused").to_string();
        assert!(why.contains("too long a path"), "{why}");
    }
}
