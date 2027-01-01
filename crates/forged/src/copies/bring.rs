//! What you have a folder's copies bring along (`pixelbots folder change shop
//! --bring node_modules,.env`): files that Git ignores, which a copy lacks,
//! cloned into it.
//!
//! Only you name them. Each is a path in the folder that no link leads out
//! of, and that Git ignores and tracks nothing of, there and in the copy:
//! what's brought never comes on a card's branch. All of it is looked at
//! again for each copy, as your folder has changed since you named it.

use crate::git::copying;
use crate::platform::{beneath, clone};
use nix::errno::Errno;
use std::os::fd::AsFd;
use std::path::{Component, Path, PathBuf};

/// Whether each of `names` can be brought along from the folder
/// `repository`; the error says why one can't. `env` is that of Forge's git
/// there.
pub async fn check(
    repository: &Path,
    env: &[(String, String)],
    names: &[String],
) -> Result<(), String> {
    for name in names {
        let looked = look(repository, env, name).await;
        looked.map_err(|why| format!("`{name}` can't be brought along: {why}"))?;
    }
    Ok(())
}

/// Bring `names` from `repository` to the copy `at`, which no bot has been
/// in: what isn't there now, each said with why.
pub async fn along(
    repository: &Path,
    at: &Path,
    env: &[(String, String)],
    names: &[String],
) -> Vec<String> {
    let mut without = Vec::new();
    for name in names {
        if let Err(why) = brought(repository, at, env, name).await {
            without.push(format!("`{name}` isn't in it: {why}"));
        }
    }
    without
}

async fn brought(
    repository: &Path,
    at: &Path,
    env: &[(String, String)],
    name: &str,
) -> Result<(), String> {
    let found = look(repository, env, name).await?;
    // By the copy's own `.gitignore`: yours may have a line you haven't
    // committed, and then Forge would commit the file on the card's branch.
    if !copying::ignores(at, env, &found.for_git).await {
        return Err("no `.gitignore` you committed has it".into());
    }
    let (from, to) = (repository.to_path_buf(), at.to_path_buf());
    let cloned = tokio::task::spawn_blocking(move || clone::into(&from, &to, &found.path)).await;
    match cloned {
        Ok(Ok(())) => Ok(()),
        Ok(Err(Errno::EXDEV | Errno::ENOTSUP)) => {
            Err("Forge's data is on another disk, and it clones files only on one".into())
        }
        Ok(Err(e)) => Err(e.desc().to_lowercase()),
        Err(e) => Err(format!("cloning it stopped: {e}")),
    }
}

/// Something to bring along, as it is in your folder now.
struct Found {
    path: PathBuf,
    /// Its path as git is asked about it: a folder's ends with `/`, as where
    /// it's asked there may be none.
    for_git: String,
}

/// `name` in the folder `repository`, if it can be brought along.
async fn look(repository: &Path, env: &[(String, String)], name: &str) -> Result<Found, String> {
    let path = inside(name)?;
    let is_folder = kind(repository, &path)?;
    let mut for_git = path.to_string_lossy().into_owned();
    if copying::tracks(repository, env, &for_git).await? {
        return Err("Git tracks it, or something in it, so a copy has that already".into());
    }
    if is_folder {
        for_git.push('/');
    }
    if !copying::ignores(repository, env, &for_git).await {
        return Err("Git doesn't ignore it, so it would be committed on a card's branch".into());
    }
    Ok(Found { path, for_git })
}

/// `name` as a path inside the folder, by its words alone.
fn inside(name: &str) -> Result<PathBuf, String> {
    let mut path = PathBuf::new();
    for part in Path::new(name).components() {
        match part {
            Component::Normal(part) if part.eq_ignore_ascii_case(".git") => {
                return Err("it's Git's own".into());
            }
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("name a file or folder inside the folder, without `..`".into());
            }
        }
    }
    // git reads a line break in a path it's given as it is, but nobody
    // could see it in what Forge says.
    if path.as_os_str().is_empty() || name.contains(char::is_control) {
        return Err("name a file or folder inside the folder".into());
    }
    Ok(path)
}

/// Whether `path` in `repository` is a folder: each folder on the way opened
/// from the one above, none a link, nor is what it names.
fn kind(repository: &Path, path: &Path) -> Result<bool, String> {
    let above = path.parent().unwrap_or(Path::new(""));
    let name = path.file_name().ok_or("it has no name")?;
    let told = |e: Errno| match e {
        Errno::ENOENT => "it isn't there".to_string(),
        Errno::ELOOP | Errno::ENOTDIR => "a link leads to it, or a file is in the way".into(),
        other => other.desc().to_lowercase(),
    };
    let parent = beneath::folder(&repository.join(above)).map_err(told)?;
    let flags = nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW;
    let found = nix::sys::stat::fstatat(parent.as_fd(), name, flags).map_err(told)?;
    match nix::sys::stat::SFlag::from_bits_truncate(found.st_mode) & nix::sys::stat::SFlag::S_IFMT {
        nix::sys::stat::SFlag::S_IFDIR => Ok(true),
        nix::sys::stat::SFlag::S_IFREG => Ok(false),
        nix::sys::stat::SFlag::S_IFLNK => Err("it's a link".into()),
        _ => Err("it's no file or folder".into()),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::git::safe_env;
    use forge_core::permissions::Hooks;

    struct Two {
        _dir: tempfile::TempDir,
        repository: PathBuf,
        copy: PathBuf,
        env: Vec<(String, String)>,
    }

    /// A repository with things to bring and things not to, and a clone of
    /// what's committed in it.
    async fn two() -> Two {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        let shop = base.join("shop");
        for (path, text) in [
            (".gitignore", "node_modules/\n.env\nlinked\nkept/\n"),
            ("a.txt", "a"),
            ("kept/tracked.txt", "t"),
        ] {
            forge_testkit::write(&shop, path, text);
        }
        let line = "git init -q -b main shop && cd shop && git add -A && git add -f kept \
                    && git -c user.name=t -c user.email=t@t commit -qm one \
                    && git worktree add -q --detach ../copy";
        let ok = std::process::Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(&base)
            .status();
        assert!(ok.expect("sh").success());
        forge_testkit::write(&base, "outside/secret.txt", "s");
        for (path, text) in [
            (".env", "KEY=1"),
            ("node_modules/a/index.js", "a"),
            ("web/node_modules/b.js", "b"),
            ("new.log", "l"),
        ] {
            forge_testkit::write(&shop, path, text);
        }
        std::os::unix::fs::symlink(base.join("outside"), shop.join("linked")).expect("a link");
        let env = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
        Two {
            env: safe_env(&shop, &env, Hooks::Off).await,
            copy: base.join("copy"),
            repository: shop,
            _dir: dir,
        }
    }

    #[tokio::test]
    async fn only_what_git_ignores_and_is_in_the_folder_is_brought() {
        let Two {
            repository,
            copy,
            env,
            _dir,
        } = two().await;
        for (name, why) in [
            ("../outside", "without `..`"),
            ("node_modules/../../outside", "without `..`"),
            ("/etc/passwd", "without `..`"),
            ("", "inside the folder"),
            (".", "inside the folder"),
            (".env\n", "inside the folder"),
            (".git", "Git's own"),
            ("web/.GIT/config", "Git's own"),
            // Git ignores this one, so only its not being there refuses it.
            ("web/.env", "it isn't there"),
            ("nowhere", "it isn't there"),
            ("linked", "it's a link"),
            ("linked/secret.txt", "a link leads to it"),
            ("a.txt", "Git tracks it"),
            ("kept", "Git tracks it, or something in it"),
            ("new.log", "Git doesn't ignore it"),
        ] {
            let named = [name.to_string()];
            let refused = check(&repository, &env, &named).await.expect_err(name);
            assert!(refused.contains(why), "{name}: {refused}");
            let without = along(&repository, &copy, &env, &named).await;
            assert_eq!(without.len(), 1, "{name}");
        }
        assert_eq!(std::fs::read_dir(&copy).unwrap().count(), 4, "as committed");

        let names = [".env", "node_modules", "web/node_modules/"].map(String::from);
        check(&repository, &env, &names).await.expect("all fit");
        let without = along(&repository, &copy, &env, &names).await;
        assert_eq!(without, Vec::<String>::new());
        assert!(copy.join("node_modules/a/index.js").exists());
        assert!(copy.join("web/node_modules/b.js").exists());
        assert!(copy.join(".env").exists());
    }

    /// A line in your `.gitignore` that you haven't committed isn't in the
    /// copy's, where Forge would then commit your keys.
    #[tokio::test]
    async fn what_only_your_uncommitted_gitignore_has_isnt_brought() {
        let two = two().await;
        let ignored = "node_modules/\n.env\n*.log\n";
        forge_testkit::write(&two.repository, ".gitignore", ignored);
        let names = ["new.log".to_string()];
        let fits = check(&two.repository, &two.env, &names).await;
        fits.expect("it's ignored here");
        let without = along(&two.repository, &two.copy, &two.env, &names).await;
        let why = "`new.log` isn't in it: no `.gitignore` you committed has it";
        assert_eq!(without, [why]);
        assert!(!two.copy.join("new.log").exists());
    }
}
