//! The settings forced on every git a bot's command runs, and on Forge's
//! own (spec §8.6).
//!
//! They go through git's environment (`GIT_CONFIG_COUNT`), which
//! beats every config file: no fsmonitor, no hooks unless the bot has
//! `hooks = "always"`, no credential helpers, no external diff, no pruning
//! a fetch isn't asked for, reflogs kept, and the diff, filter and merge
//! drivers the repo's config names made harmless.

use super::git_raw;
use crate::platform::sandbox::walled;
use forge_core::git::{Unforced, merge_options_fit, only_gits, publishes_snapshots};
use forge_core::permissions::Hooks;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

mod elsewhere;

/// Settings forced on every command a bot runs. A bare repo is used only
/// when named: files a bot writes can look like one (`HEAD`, `objects/`,
/// `config`) without any `.git` in their paths, and its config would be
/// git's. The programs a config can name run as git's own, so they are
/// pinned to the usual ones, and nothing is signed. A repository named by
/// its path is refused: git starts the other end's git without these
/// settings, under that repository's own config and hooks. A fetch prunes
/// only when told to (`--prune`, checked by `forge_core::git`): pruning
/// turned on in a config can delete local branches and tags, which no
/// snapshot saves. Every branch keeps a reflog, as git's default is: a
/// branch moved by `branch -f`, a rebase or a fetch keeps its old commits
/// in it; and no reflog entry expires (git's own default is 90 days, 30
/// for a commit nothing else reaches), so `gc` never takes them. An
/// address `<name>::<rest>` of a transport Forge lets through is rewritten
/// to one of a name it doesn't ([`REFUSED`]), wherever git takes it from:
/// a remote, a submodule, `.gitmodules`. New settings go last: a bot's
/// tests may name one by its number.
pub(super) const FORCED: &[(&str, &str)] = &[
    ("safe.bareRepository", "explicit"),
    ("core.fsmonitor", "false"),
    ("credential.helper", ""),
    ("core.askPass", ""),
    ("core.sshCommand", "ssh"),
    // `diff` would have git show a submodule's changes by the submodule's
    // own config, which may be in none that Forge finds ([`elsewhere`]).
    ("diff.submodule", "short"),
    ("protocol.ext.allow", "never"),
    ("core.pager", "cat"),
    ("commit.gpgSign", "false"),
    ("tag.gpgSign", "false"),
    ("gpg.program", "gpg"),
    ("gpg.ssh.program", "ssh-keygen"),
    ("gpg.x509.program", "gpgsm"),
    ("protocol.file.allow", "never"),
    ("fetch.prune", "false"),
    ("fetch.pruneTags", "false"),
    ("core.logAllRefUpdates", "true"),
    ("gc.reflogExpire", "never"),
    ("gc.reflogExpireUnreachable", "never"),
    // A checkout or reset goes into no repository a bot may have planted.
    ("submodule.recurse", "false"),
    // One for each of `TRANSPORTS`.
    ("url.refused-by-forge::.insteadOf", "https::"),
    ("url.refused-by-forge::.insteadOf", "ssh::"),
    ("url.refused-by-forge::.insteadOf", "http::"),
    ("url.refused-by-forge::.insteadOf", "git::"),
];

/// The transport an address is given where the one it names would start a
/// program: none Forge lets through, so git says
/// `transport 'refused-by-forge' not allowed` and starts nothing.
const REFUSED: &str = "refused-by-forge";

/// The config keys Forge makes harmless when a config sets them
/// ([`disarm`]). git lists a key with its first and last parts in lowercase.
/// The name between them may be empty (`[filter ""]`) where the pattern says
/// `.*`. For the others git takes nothing from such a one, and for a branch
/// it stops at what would be forced for it.
const DISARMED: &[&str] = &[
    // The programs of a diff, filter or merge driver.
    r"(diff|filter|merge)\..*\.(command|textconv|clean|smudge|process|driver)",
    // The program every diff is shown by.
    r"diff\.external",
    // The programs of the other end of a fetch or push, the one a remote
    // names in place of a transport, and a remote's pruning.
    r"remote\..*\.(uploadpack|receivepack|prune|prunetags|vcs)",
    // What a push that names no ref sends, which can be every one.
    r"remote\..*\.(mirror|push)",
    // How soon reflog entries expire, for all refs or those a pattern matches.
    r"gc\.(.+\.)?(reflogexpire|reflogexpireunreachable)",
    // Programs that tell which objects `gc` keeps: git starts every one.
    r"gc\.recentobjectshook",
    r"hook\..*\.command",
    // How a submodule is updated, which may be a command.
    r"submodule\..+\.update",
    // The merge strategies: for one that isn't its own git starts a program.
    r"pull\.(twohead|octopus)",
    r"branch\..+\.mergeoptions",
    // The programs a hunk is shown through, an archive is compressed with, a
    // trailer's value or a key to sign with comes from, and one that lists
    // the refs of a repository objects are borrowed from.
    r"interactive\.difffilter",
    r"tar\..*\.command",
    r"trailer\..*\.(command|cmd)",
    r"gpg\.ssh\.defaultkeycommand",
    r"core\.alternaterefscommand",
    // What shows a page of git's manual.
    r"help\.format",
    r"man\..*\.(cmd|path)",
    // An alias stands before a command git is to lose, and this is the one
    // of those a bot may run. It may be named in a section of its own.
    r"alias\.(\.?whatchanged|whatchanged\.command)",
];

/// The transports git may use to reach another repository: the ones it
/// speaks itself to a server. For any other name, in an address
/// `<name>::<rest>` or `<name>://<rest>`, git starts a program
/// `git-remote-<name>` from the `PATH`, which the command didn't name;
/// `file` and `ext` are a repository on this Mac and a command. It starts
/// one for `<name>::<rest>` with one of these names too, or with none on
/// the `PATH` the alias `remote-<name>` of a config: [`FORCED`] rewrites
/// such an address, and [`rewritten_into`] says where a config's own
/// rewrite would undo that.
const TRANSPORTS: [&str; 4] = ["https", "ssh", "http", "git"];

/// The config keys that say which transports git may use, for all
/// (`protocol.allow`) or for one (`protocol.<name>.allow`). [`FORCED`]
/// sets two of them, so a git that reads the config finds some.
const TRANSPORT_KEYS: &str = r"^protocol\.(.+\.)?allow$";

/// The config keys that rewrite an address: one that starts with the
/// key's value starts with `<base>` instead (`url.<base>.insteadOf`, and
/// for a push `pushInsteadOf`). A base may be empty.
const REWRITE_KEYS: &str = r"^url\..*\.(insteadof|pushinsteadof)$";

/// The config keys that lead to configs [`elsewhere`]: a file git reads
/// where a condition holds, and where a submodule's repository is (with
/// `extensions.submodulePathConfig`).
const ELSEWHERE_KEYS: &str = r"^(includeif\..+\.path|submodule\..+\.gitdir)$";

/// The config keys that say there is a remote: its address, or what's
/// fetched from it, where another key's rewrite makes its name an address.
const REMOTE_KEYS: &str = r"^remote\..+\.(url|pushurl|fetch)$";

/// What is forced for a program that shows a diff. git has no value for
/// "none", and an empty one fails every diff without saying why. A 1 would
/// say that the files differ, where the config trusts it (`trustExitCode`);
/// what git gives the program after this is a comment.
const NO_DIFF_PROGRAM: &str =
    "echo 'Forge starts no diff program a git config names: add --no-ext-diff' >&2; exit 2 #";

/// The environment for a bot's command: `env` without any `GIT_` variable
/// it had, plus the forced settings (spec §8.6).
pub async fn safe_env(cwd: &Path, env: &[(String, String)], hooks: Hooks) -> Vec<(String, String)> {
    Configs::read(cwd, env).await.env(hooks)
}

/// What the configs git may read for a command say, read once for each
/// environment made of it: one for the bot's git, where hooks may run, and
/// one for Forge's own beside it, where none does.
pub struct Configs {
    /// The environment they were read in, without any `GIT_` variable.
    env: Vec<(String, String)>,
    /// What the config in the folder sets, then those elsewhere.
    set: Vec<(String, String)>,
    /// The remotes the config in the folder has.
    remotes: HashSet<String>,
    /// `GIT_ALLOW_PROTOCOL`.
    transports: String,
}

impl Configs {
    /// Read those for a command in `cwd` with the environment `env`.
    pub async fn read(cwd: &Path, env: &[(String, String)]) -> Self {
        let env: Vec<(String, String)> = env
            .iter()
            .filter(|(name, _)| !name.starts_with("GIT_"))
            .cloned()
            .collect();
        // Read with the settings forced, as every git of Forge's runs.
        let mut reading = env.clone();
        reading.push(("GIT_CONFIG_COUNT".into(), FORCED.len().to_string()));
        for (i, (key, value)) in FORCED.iter().enumerate() {
            reading.push((format!("GIT_CONFIG_KEY_{i}"), (*key).to_string()));
            reading.push((format!("GIT_CONFIG_VALUE_{i}"), (*value).to_string()));
        }
        let own = in_config(cwd, &reading).await;
        let known = own.as_ref().ok();
        let others = elsewhere::configs(cwd, &reading, known.unwrap_or(&Config::default())).await;
        let transports = match &own {
            Ok(Config { set, .. }) => {
                // What those configs say of a transport is for git there, but
                // a rewrite in one starts a program there too.
                let rewrites = others.iter().filter(|(key, _)| key.starts_with("url."));
                let set: Vec<_> = set.iter().chain(rewrites).cloned().collect();
                for name in TRANSPORTS {
                    if let Some(key) = rewritten_into(&set, name) {
                        tracing::warn!(
                            key,
                            transport = name,
                            "git's config rewrites an address into one git starts a program for: its transport isn't let through"
                        );
                    }
                }
                transports(&set)
            }
            Err(why) => {
                let at = cwd.display();
                tracing::warn!(%at, error = %why, "git's config can't be read: no transport is let through");
                String::new()
            }
        };
        let Config {
            mut set,
            mut remotes,
            ..
        } = own.unwrap_or_default();
        remotes.extend(remotes_of(&set).map(str::to_string));
        // git makes a remote of each setting of `[remote ""]` (`.vcs`), so
        // what's forced for one that isn't here would add some.
        set.extend(
            others
                .into_iter()
                .filter(|(key, _)| !key.starts_with("remote..")),
        );
        Self {
            env,
            set,
            remotes,
            transports,
        }
    }

    /// The environment for a command, in which hooks run if `hooks` says so.
    pub fn env(&self, hooks: Hooks) -> Vec<(String, String)> {
        let mut config: Vec<(String, String)> = FORCED
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        if hooks == Hooks::Off {
            config.push(("core.hooksPath".into(), "/dev/null".into()));
        }
        for (key, value) in &self.set {
            if key.starts_with("protocol.") || key.starts_with("url.") {
                continue;
            }
            // A hook a config names (`hook.<name>.command`) is a hook: it
            // runs only where hooks do.
            if key.starts_with("hook.") && hooks != Hooks::Off {
                continue;
            }
            for forced in disarm(key, value) {
                if !config.contains(&forced) {
                    config.push(forced);
                }
            }
        }
        // A setting forced for a remote makes it one here, with its name for
        // an address: `fetch --all` would fail on it. It passes it by, and
        // does so too where the config that has it comes to hold.
        let elsewhere: BTreeSet<String> = remotes_of(&config)
            .filter(|remote| !self.remotes.contains(*remote))
            .map(str::to_string)
            .collect();
        for remote in elsewhere {
            config.push((format!("remote.{remote}.skipFetchAll"), "true".into()));
        }
        let mut out = self.env.clone();
        out.push(("GIT_CONFIG_COUNT".into(), config.len().to_string()));
        for (i, (key, value)) in config.into_iter().enumerate() {
            out.push((format!("GIT_CONFIG_KEY_{i}"), key));
            out.push((format!("GIT_CONFIG_VALUE_{i}"), value));
        }
        for (name, value) in [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_PAGER", "cat"),
            ("GIT_EDITOR", ":"),
            ("GIT_SEQUENCE_EDITOR", ":"),
            // No program between git and a `git://` server: of several
            // `core.gitProxy` git goes by the first, so a setting forced
            // after the config's can't say so.
            ("GIT_PROXY_COMMAND", ""),
            // Whatever a config says of a transport, and whoever wrote it.
            ("GIT_ALLOW_PROTOCOL", self.transports.as_str()),
        ] {
            out.push((name.into(), value.into()));
        }
        out
    }
}

/// What a config says of the keys Forge looks at.
#[derive(Default)]
struct Config {
    /// What it sets of the keys [`DISARMED`], [`TRANSPORT_KEYS`] and
    /// [`REWRITE_KEYS`] cover, each with its value, in git's order: the last
    /// of a key is the one git goes by.
    set: Vec<(String, String)>,
    /// The files it has git read where a condition holds, as git is to be
    /// given them.
    included: Vec<String>,
    /// Where it says a submodule's repository is.
    git_dirs: Vec<PathBuf>,
    /// The remotes [`REMOTE_KEYS`] say it has.
    remotes: HashSet<String>,
}

/// What the config git would read in `cwd` says, or why it can't be read.
async fn in_config(cwd: &Path, env: &[(String, String)]) -> Result<Config, String> {
    let disarmed = DISARMED.join("|");
    let keys =
        format!("^({disarmed})$|{TRANSPORT_KEYS}|{REWRITE_KEYS}|{ELSEWHERE_KEYS}|{REMOTE_KEYS}");
    let args = ["config", "--null", "--show-origin", "--get-regexp", &keys];
    let listed = git_raw(cwd, env, &args).await?;
    let listed = String::from_utf8_lossy(&listed);
    let mut config = Config::default();
    // `<origin>`, then `<key>\n<value>`, or the key alone for a bare `key`.
    let mut parts = listed.split_terminator('\0');
    while let (Some(origin), Some(entry)) = (parts.next(), parts.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        if key.starts_with("includeif.") {
            config.included.push(included(cwd, origin, value));
        } else if key.starts_with("submodule.") && key.ends_with(".gitdir") {
            config.git_dirs.push(value.into());
        } else if let Some((remote, "url" | "pushurl" | "fetch")) = remote_setting(key) {
            config.remotes.insert(remote.to_string());
        } else {
            config.set.push((key.to_string(), value.to_string()));
        }
    }
    Ok(config)
}

/// The remote and which of its settings `key` is, if it's a remote's.
fn remote_setting(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("remote.")?.rsplit_once('.')
}

/// The remotes `set` has a setting of.
fn remotes_of(set: &[(String, String)]) -> impl Iterator<Item = &str> {
    set.iter()
        .filter_map(|(key, _)| Some(remote_setting(key)?.0))
}

/// The file `path` names in the config `origin` that git read in `cwd`:
/// one that's relative starts from the folder of the file it's in, itself
/// named from the top of the repository. git knows what `~` and `%(prefix)`
/// stand for.
fn included(cwd: &Path, origin: &str, path: &str) -> String {
    if path.starts_with(['/', '~']) || path.starts_with("%(prefix)/") {
        return path.to_string();
    }
    let file = Path::new(origin.strip_prefix("file:").unwrap_or(origin));
    let top = walled::top(cwd).unwrap_or(cwd);
    let folder = file.parent().unwrap_or(file);
    top.join(folder).join(path).to_string_lossy().into_owned()
}

/// `GIT_ALLOW_PROTOCOL` for a config that sets `set`: those of
/// [`TRANSPORTS`] the config lets every git use, which is all of them
/// unless it says otherwise. One it lets only a git you start yourself use
/// (`user`) is left out: the variable can't say so, and a bot's isn't.
/// So is one a rewrite of the config's could start a program for
/// ([`rewritten_into`]).
fn transports(set: &[(String, String)]) -> String {
    let said = |key: &str| set.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v);
    let allowed = |name: &&str| {
        said(&format!("protocol.{name}.allow"))
            .or_else(|| said("protocol.allow"))
            .is_none_or(|policy| policy.eq_ignore_ascii_case("always"))
            && rewritten_into(set, name).is_none()
    };
    let allowed: Vec<&str> = TRANSPORTS.into_iter().filter(allowed).collect();
    allowed.join(":")
}

/// The first key of `set` whose rewrite could turn an address into
/// `<name>::<rest>`, for which git starts a program: its base starts with
/// `<name>::`, or is the start of it, the rest following in the address
/// (`url.ss.insteadOf = a/b` makes `a/bh::y` into `ssh::y`). git goes by
/// the longest rewrite that fits an address and, of two as long, by the
/// config's before Forge's own, so the transport is given up instead: an
/// address people rewrite to (`git@github.com:`, `ssh://git@github.com/`)
/// is neither.
fn rewritten_into<'a>(set: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let program = format!("{name}::");
    set.iter().map(|(key, _)| key.as_str()).find(|key| {
        let base = key.strip_prefix("url.").and_then(|rest| {
            rest.strip_suffix(".insteadof")
                .or_else(|| rest.strip_suffix(".pushinsteadof"))
        });
        base.is_some_and(|base| program.starts_with(base) || base.starts_with(&program))
    })
}

/// What makes one key, set to `value`, harmless: filters do nothing, a diff
/// a program would show fails and says how to have git's own, a textconv
/// shows the file as it is, a merge driver always conflicts, a remote's
/// other end is git's own and its program one git refuses, a remote prunes
/// only when told to and is no mirror (`push --mirror` is refused too), a
/// submodule a command would update is left as it is (one git updates
/// itself stays so), a merge goes by git's own strategies (and by the
/// config's, if they are), a trailer says what was typed, an archive is
/// compressed by git or not made, the manual is shown in `man`, and reflog
/// entries never expire. Not git's defaults for those (90 days, 30 for
/// commits the ref no longer reaches, never for `refs/stash`): a pattern
/// may match the stash, and a config may keep entries longer.
///
/// A key set more than once is made harmless if one of its values isn't:
/// git goes by the last of most, but a rebase by the first `pull.twohead`.
fn disarm(key: &str, value: &str) -> Vec<(String, String)> {
    let Some((named, setting)) = key.rsplit_once('.') else {
        return Vec::new();
    };
    let section = key.split('.').next().unwrap_or_default();
    let set = |key: &str, value: &str| (key.to_string(), value.to_string());
    let instead = match (section, setting) {
        ("hook", _) => return vec![set(&format!("{named}.enabled"), "false")],
        // Nothing is pruned on the way of another command; one that's for
        // that is refused ([`refuses_by`]).
        ("gc", "recentobjectshook") => {
            return vec![set("gc.auto", "0"), set("maintenance.auto", "false")];
        }
        // git goes by this one before the `command` of the same trailer.
        ("trailer", _) => return vec![set(&format!("{named}.cmd"), "printf %s")],
        ("alias", _) => return vec![set("alias.whatchanged", "log --raw --no-merges")],
        (_, "clean" | "smudge" | "process") => {
            return vec![set(key, ""), set(&format!("{named}.required"), "false")];
        }
        ("submodule", _) if !value.starts_with('!') => return Vec::new(),
        ("pull", _) if only_gits(value) => return Vec::new(),
        ("branch", _) if merge_options_fit(value) => return Vec::new(),
        ("remote", "push") if !publishes_snapshots(value) => return Vec::new(),
        // git leaves these out of most of what the others match; a push by
        // them is refused ([`refuses_by`]).
        ("remote", "push") => "^refs/forge/*",
        ("submodule", _) => "none",
        ("pull", "twohead") => "ort",
        ("pull", _) => "octopus",
        ("interactive", _) | (_, "textconv") => "cat",
        // git's own way for its two formats.
        ("tar", _) if matches!(named, "tar.tgz" | "tar.tar.gz") => "git archive gzip",
        ("core", _) => "true",
        ("diff", _) => NO_DIFF_PROGRAM,
        ("man", "path") if named == "man.woman" => "emacsclient",
        ("man", "path") if named == "man.konqueror" => "kfmclient",
        ("man" | "help", _) => "man",
        // The program `false`; for pruning and a mirror, no.
        ("gpg" | "tar", _) | (_, "driver" | "prune" | "prunetags" | "mirror") => "false",
        (_, "reflogexpire" | "reflogexpireunreachable") => "never",
        (_, "uploadpack") => "git-upload-pack",
        (_, "receivepack") => "git-receive-pack",
        (_, "vcs") => REFUSED,
        _ => "",
    };
    vec![set(key, instead)]
}

/// Whether a command that goes by `key` is refused for what a config `env`,
/// from [`safe_env`], was made for sets it to: a program, or for a push
/// Forge's snapshots, which none of the settings in `env` keeps git from.
/// What [`disarm`] forces for it says so.
pub fn refuses_by(env: &[(String, String)], key: Unforced) -> bool {
    let forced = |set: &str| match key {
        Unforced::Strategy => set == "pull.twohead",
        Unforced::RecentObjects => set == "gc.auto",
        Unforced::Push => matches!(set.rsplit_once('.'), Some((_, "push"))),
    };
    env.iter()
        .any(|(name, set)| name.starts_with("GIT_CONFIG_KEY_") && forced(set))
}

/// `env`, from [`safe_env`], with `settings` forced too, after its own.
pub fn with_settings(
    env: &[(String, String)],
    settings: &[(String, String)],
) -> Vec<(String, String)> {
    let count = |(name, value): &(String, String)| {
        (name == "GIT_CONFIG_COUNT")
            .then(|| value.parse::<usize>().ok())
            .flatten()
    };
    let had = env.iter().find_map(count).unwrap_or(0);
    let mut out: Vec<(String, String)> = env
        .iter()
        .filter(|(name, _)| name != "GIT_CONFIG_COUNT")
        .cloned()
        .collect();
    for (i, (key, value)) in settings.iter().enumerate() {
        out.push((format!("GIT_CONFIG_KEY_{}", had + i), key.clone()));
        out.push((format!("GIT_CONFIG_VALUE_{}", had + i), value.clone()));
    }
    out.push((
        "GIT_CONFIG_COUNT".into(),
        (had + settings.len()).to_string(),
    ));
    out
}

#[cfg(test)]
mod tests;
