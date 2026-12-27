//! `forge status`, `doctor`, `factory …`, `secret …` and `daemon …`.

use crate::launch::{self, LABEL};
use anyhow::Context as _;
use clap::Subcommand;
use forge::text::clean;
use forge::when::date_and_clock;
use forge::{Client, ClientError};
use forge_proto::{
    Check, CheckStatus, DaemonStatus, FactoryParams, FactorySummary, InitParams, NewFolder,
    PathParams, ProjectInfo, SecretInfo, SecretNameParams, SecretSetParams, ValidateResult, code,
    method,
};
use std::io::IsTerminal;
use std::path::Path;

#[derive(Subcommand)]
pub enum FactoryCommand {
    /// Create a starter factory in a folder and register it. A factory is
    /// your bots and what they may do, kept in its own folder, apart from
    /// the code they work on.
    Init {
        /// A new folder for the factory, not your project's folder, e.g.
        /// `~/factories/shop`.
        folder: String,
        /// The folder with your code, e.g. `~/code/shop`, which the
        /// factory's first project works in. Without it, the project's bots
        /// work without files until you give it a folder.
        #[arg(long)]
        code: Option<String>,
        /// Defaults to the folder's name, from its first letter on.
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// The model its bots run in Claude Code, e.g. `sonnet`. Defaults to
        /// Claude Code's own.
        #[arg(long)]
        model: Option<String>,
        /// Starter bots to add at once, e.g. `developer,reviewer`, or `all`.
        /// The lead is there without it, as every factory has one, and `forge`
        /// suggests others the first time it opens.
        #[arg(long, value_delimiter = ',')]
        bots: Vec<String>,
    },
    /// Serve an existing factory folder.
    Register { folder: String },
    /// Check a factory folder and list every problem.
    Validate { folder: String },
    /// Load the factory's files again.
    Reload,
    /// List registered factories.
    List,
}

#[derive(Subcommand)]
pub enum SecretCommand {
    /// Set this Mac's value for a secret a bot is granted, e.g.
    /// `STRIPE_TEST_KEY`. The value is typed hidden, or read from standard
    /// input, all of it, when that isn't a terminal (`op read … | forge
    /// secret set NAME`).
    Set { name: String },
    /// The secrets the factory's bots are granted: where each is used and
    /// whether it's set here (names only).
    List,
    /// Remove this Mac's value for a secret.
    Delete {
        name: String,
        /// Don't ask first.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum DaemonCommand {
    /// Start forged (installs the login item on macOS the first time).
    Start,
    /// Stop forged; the next forge command starts it again.
    Stop,
    /// Restart forged; running runs are suspended and continue.
    Restart,
    /// Install forged as a login item (macOS).
    Install,
    /// Remove the login item and stop forged.
    Uninstall,
}

pub async fn status(client: &Client) -> anyhow::Result<()> {
    let s: DaemonStatus = client.call(method::DAEMON_STATUS, ()).await?;
    println!(
        "forged {} (pid {}) · protocol {} · {} active run(s)",
        clean(&s.version),
        s.pid,
        s.protocol,
        s.active_runs
    );
    if let Some(build) = launch::check_build(client).await {
        println!("{}", check_line(&build));
    }
    println!("data {}", clean(&s.data_dir));
    if s.factories.is_empty() {
        println!("no factory yet; create one with `forge factory init <folder>`");
    }
    for f in &s.factories {
        println!("{}", factory_line(f));
    }
    Ok(())
}

/// `forge me`: show your handle, set it, or clear it.
pub async fn me(client: &Client, handle: Option<String>, clear: bool) -> anyhow::Result<()> {
    let me: forge_proto::MeInfo = if handle.is_some() || clear {
        client
            .call(method::ME_SET, forge_proto::MeSetParams { handle })
            .await?
    } else {
        client.call(method::ME_GET, ()).await?
    };
    println!("{}", me_line(me.handle.as_deref()));
    Ok(())
}

/// Your handle on this Mac, or how to set one.
fn me_line(handle: Option<&str>) -> String {
    match handle.map(clean) {
        Some(h) => format!("you're @{h} on this Mac; bots mention you by @{h} or @you"),
        None => "no handle yet; bots mention you by @you (set one: `forge me <handle>`)".into(),
    }
}

pub async fn doctor(client: &Client) -> anyhow::Result<()> {
    let checks = launch::doctor(client).await?;
    let mut failed = false;
    for c in &checks {
        failed |= c.status == CheckStatus::Fail;
        println!("{}", check_line(c));
    }
    if failed {
        anyhow::bail!("some checks failed");
    }
    Ok(())
}

fn check_line(c: &Check) -> String {
    let glyph = forge::glyphs::check(c.status).glyph;
    format!("{glyph} {:<22} {}", clean(&c.name), clean(&c.detail))
}

pub async fn factory(
    client: &Client,
    factory: Option<String>,
    command: FactoryCommand,
) -> anyhow::Result<()> {
    match command {
        FactoryCommand::Init {
            folder,
            code,
            id,
            name,
            model,
            bots,
        } => {
            let path = absolute(&folder)?;
            let code = code.as_deref().map(code_folder).transpose()?;
            let id = id
                .or_else(|| forge::folders::id_of(&path))
                .context("the folder's name has no letter to name the factory by: add `--id`")?;
            let params = InitParams {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                model,
                path: path.display().to_string(),
                folder: code,
            };
            let has_code = params.folder.is_some();
            let f: FactorySummary = registered(client.call(method::FACTORY_INIT, params).await)?;
            println!("{}", factory_line(&f));
            let picked = !bots.is_empty();
            if picked {
                println!("{}", add_starters(client, &f.id, bots).await?);
            }
            let params = FactoryParams {
                factory: Some(f.id),
            };
            let projects: Vec<ProjectInfo> = client.call(method::PROJECT_LIST, params).await?;
            let main = projects.iter().find(|p| p.main);
            let unlinked = main.filter(|_| !has_code).map(|p| p.name.as_str());
            println!("{}", next(unlinked, picked));
        }
        FactoryCommand::Register { folder } => {
            let path = absolute(&folder)?.display().to_string();
            let f: FactorySummary = registered(
                client
                    .call(method::FACTORY_REGISTER, PathParams { path })
                    .await,
            )?;
            println!("{}", factory_line(&f));
        }
        FactoryCommand::Validate { folder } => {
            let path = absolute(&folder)?.display().to_string();
            let r: ValidateResult = client
                .call(method::FACTORY_VALIDATE, PathParams { path })
                .await?;
            for line in validated(&r) {
                println!("{line}");
            }
            if !r.ok {
                anyhow::bail!("{} problem(s)", r.issues.len());
            }
        }
        FactoryCommand::Reload => {
            reload(client, factory).await?;
        }
        FactoryCommand::List => {
            let list: Vec<FactorySummary> = client.call(method::FACTORY_LIST, ()).await?;
            for f in &list {
                println!("{}", factory_line(f));
            }
        }
    }
    Ok(())
}

/// The folder with your code, `written`, under the name it's linked as.
fn code_folder(written: &str) -> anyhow::Result<NewFolder> {
    // `.` has no name of its own.
    let path = std::path::absolute(forge::folders::Here::now().whole(written))?;
    let name = forge::folders::id_of(&path).with_context(|| {
        format!(
            "{} has no letter in its name to link it by: leave `--code` out, and link it with \
             `forge folder link <name> <path>`",
            path.display()
        )
    })?;
    Ok(NewFolder {
        name,
        path: path.display().to_string(),
    })
}

/// What to do after a factory is made: give `main`, the project it came
/// with, a folder if it has none, and open Forge.
fn next(main: Option<&str>, picked: bool) -> String {
    let link = match main.map(clean) {
        Some(main) => format!(
            "say where your code is, `forge folder link <name> <path>`, and have {main} work \
             there, `forge project change {main} --folder <name>`; then "
        ),
        None => String::new(),
    };
    let to = if picked {
        "talk to the bots"
    } else {
        "pick your bots"
    };
    format!(
        "next: {link}run `forge` in the folder with your code to {to}. They run in Claude Code, \
         so log in once with `claude`."
    )
}

/// The starter's bot that leads (spec §6.1), which a new factory has.
const LEAD: &str = "lead";

/// Add the starter bots named to the new factory, every one of them for
/// `all`, beside the lead, which is there: which were added.
async fn add_starters(client: &Client, factory: &str, bots: Vec<String>) -> anyhow::Result<String> {
    let mut bots: Vec<String> = if bots.iter().any(|b| b == "all") {
        let ask = forge_proto::StarterSuggestParams {
            factory: Some(factory.to_string()),
            ..Default::default()
        };
        let all: forge_proto::StarterSuggestions =
            client.call(method::STARTER_SUGGEST, ask).await?;
        all.bots.into_iter().map(|b| b.id).collect()
    } else {
        bots
    };
    bots.retain(|bot| bot != LEAD);
    let leads = "lead is there: it answers your messages that name no bot.";
    if bots.is_empty() {
        return Ok(leads.into());
    }
    let params = forge_proto::StarterAddParams {
        factory: Some(factory.to_string()),
        bots,
        narrowed: std::collections::BTreeMap::new(),
    };
    let added: forge_proto::StarterAdded = client.call(method::STARTER_ADD, params).await?;
    Ok(format!("added {}. {leads}", clean(&added.bots.join(", "))))
}

/// Load the factory's files again, and say which changes to them wait for
/// your yes. After a problem too: it's in the version in force, and the
/// change that waits may be its repair.
async fn reload(client: &Client, factory: Option<String>) -> anyhow::Result<()> {
    let params = super::factory_params(factory.clone());
    let loaded = registered(client.call(method::FACTORY_RELOAD, params).await);
    if let Ok(f) = &loaded {
        println!("{}", factory_line(f));
    }
    let held = super::approvals::held_files(client, factory).await;
    for line in held.iter().flatten() {
        println!("{line}");
    }
    loaded?;
    held?;
    Ok(())
}

pub async fn secret(
    client: &Client,
    factory: Option<String>,
    command: SecretCommand,
) -> anyhow::Result<()> {
    match command {
        SecretCommand::Set { name } => {
            let value = if std::io::stdin().is_terminal() {
                rpassword::prompt_password(format!("{name}: "))?
            } else {
                // All of it: a key file has many lines. forged trims the ends.
                std::io::read_to_string(std::io::stdin())?
            };
            let params = SecretSetParams {
                factory,
                name: name.clone(),
                value,
            };
            let () = client.call(method::SECRET_SET, params).await?;
            println!("✓ {}", secret_set(&name));
        }
        SecretCommand::List => {
            let list: Vec<SecretInfo> = client
                .call(method::SECRET_LIST, FactoryParams { factory })
                .await?;
            if list.is_empty() {
                println!("No bot is granted a secret (`secrets` in a bot.toml).");
            }
            for s in list {
                println!("{}", secret_line(&s));
            }
        }
        SecretCommand::Delete { name, yes } => {
            let question = format!("Delete this Mac's value for {name}?");
            if !super::confirmed(&question, yes)? {
                println!("Kept.");
                return Ok(());
            }
            let params = SecretNameParams {
                factory,
                name: name.clone(),
            };
            let () = client.call(method::SECRET_DELETE, params).await?;
            println!("✓ {}", secret_deleted(&name));
        }
    }
    Ok(())
}

/// What setting this Mac's value for the secret `name` came to, as
/// Settings says it too.
pub fn secret_set(name: &str) -> String {
    format!("{name} set on this Mac")
}

/// What deleting this Mac's value for it came to.
pub fn secret_deleted(name: &str) -> String {
    format!("{name} deleted from this Mac")
}

/// A secret as listed: `✓ STRIPE_TEST_KEY  qa: npm test · last given 2026-12-16 14:03`.
fn secret_line(s: &SecretInfo) -> String {
    let mark = if s.set { "✓" } else { "·" };
    let used: Vec<String> = s
        .used_by
        .iter()
        .map(|u| clean(&format!("{}: {}", u.bot, u.commands.join(", "))))
        .collect();
    let when = s.last_used_ms;
    let when = when.map(|at| format!(" · last given {}", date_and_clock(at)));
    let unset = if s.set { "" } else { " · not set here" };
    format!(
        "{mark} {}  {}{unset}{}",
        clean(&s.name),
        used.join("; "),
        when.unwrap_or_default()
    )
}

pub async fn daemon(command: DaemonCommand) -> anyhow::Result<()> {
    match command {
        DaemonCommand::Start => {
            let client = launch::connect().await?;
            let version = clean(&client.daemon.daemon_version);
            println!("forged {version} is running");
        }
        DaemonCommand::Install => {
            launch::install()?;
            println!("✓ forged installed as a login item ({LABEL})");
        }
        DaemonCommand::Uninstall => {
            launch::uninstall()?;
            println!("✓ login item removed");
        }
        DaemonCommand::Stop => {
            let stopped = launch::stop()?;
            let said = if stopped {
                "✓ forged stopped"
            } else {
                "forged isn't running"
            };
            println!("{said}");
        }
        DaemonCommand::Restart => {
            launch::stop()?;
            let client = launch::connect().await?;
            let version = clean(&client.daemon.daemon_version);
            println!("✓ forged {version} restarted");
        }
    }
    Ok(())
}

/// A factory and how it is; for one that can't be used, why, and under it
/// what loads it again, as forged doesn't by itself.
fn factory_line(f: &FactorySummary) -> String {
    let (id, path) = (clean(&f.id), clean(&f.path));
    match &f.problem {
        None => format!("✓ {id} · {} · {} bots · {path}", clean(&f.name), f.bots),
        Some(why) => format!(
            "× {id} · degraded: {} · {path}\n  \
             once that's fixed: `forge factory reload --factory {id}`",
            clean(why)
        ),
    }
}

/// What a check of a factory's folder found: that it's valid and what of its
/// files Forge ignores, or every problem.
fn validated(r: &ValidateResult) -> Vec<String> {
    if !r.ok {
        return r.issues.iter().map(issue_line).collect();
    }
    let valid = format!("✓ {} is valid", clean(r.factory.as_deref().unwrap_or("")));
    let ignored = r
        .ignored
        .iter()
        .map(|i| format!("! {}: {}", clean(&i.file), clean(&i.message)));
    std::iter::once(valid).chain(ignored).collect()
}

/// A problem in one of a factory's files.
fn issue_line(i: &forge_proto::Issue) -> String {
    format!("× {}: {}", clean(&i.file), clean(&i.message))
}

/// Print every issue of an invalid factory before failing.
fn registered(result: Result<FactorySummary, ClientError>) -> anyhow::Result<FactorySummary> {
    match result {
        Err(ClientError::Rpc(e)) if e.code == code::INVALID_FACTORY => {
            let issues: Vec<forge_proto::Issue> = e
                .data
                .clone()
                .and_then(|d| serde_json::from_value(d).ok())
                .unwrap_or_default();
            for i in &issues {
                eprintln!("{}", issue_line(i));
            }
            Err(e.into())
        }
        other => Ok(other?),
    }
}

fn absolute(folder: &str) -> anyhow::Result<std::path::PathBuf> {
    let path = Path::new(folder);
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use forge_proto::{ApprovalInfo, Response, RpcError, SecretUse, encode};

    #[test]
    fn a_secrets_uses_are_printed_without_escapes() {
        let s = SecretInfo {
            name: "STRIPE_TEST_KEY".into(),
            set: true,
            store: "file".into(),
            used_by: vec![SecretUse {
                bot: "qa".into(),
                commands: vec!["npm \u{1b}]0;pwned\u{7}test".into()],
            }],
            last_used_ms: None,
        };
        assert_eq!(secret_line(&s), "✓ STRIPE_TEST_KEY  qa: npm test");
    }

    /// What forged says of itself, of a factory and of its files' problems
    /// may quote a file or a program's words.
    #[test]
    fn what_forged_says_is_printed_without_escapes() {
        let odd = |word: &str| format!("{word}\u{1b}[2J");
        let check = Check {
            name: odd("claude"),
            status: CheckStatus::Warn,
            detail: odd("not on the PATH"),
        };
        assert_eq!(
            check_line(&check),
            "! claude                 not on the PATH"
        );
        let mut f = FactorySummary {
            id: odd("acme"),
            name: odd("Acme"),
            path: odd("/factories/acme"),
            state: forge_proto::FactoryState::Ok,
            problem: None,
            bots: 2,
        };
        assert_eq!(factory_line(&f), "✓ acme · Acme · 2 bots · /factories/acme");
        f.problem = Some(odd("forge.toml: unknown field"));
        assert_eq!(
            factory_line(&f),
            "× acme · degraded: forge.toml: unknown field · /factories/acme\n  \
             once that's fixed: `forge factory reload --factory acme`"
        );
        let issue = forge_proto::Issue {
            file: odd("bots/qa/bot.toml"),
            message: odd("unknown field `x`"),
        };
        assert_eq!(issue_line(&issue), "× bots/qa/bot.toml: unknown field `x`");
        assert_eq!(
            me_line(Some(&odd("erik"))),
            "you're @erik on this Mac; bots mention you by @erik or @you"
        );
        let secret = SecretInfo {
            name: odd("STRIPE_TEST_KEY"),
            set: false,
            store: "file".into(),
            used_by: Vec::new(),
            last_used_ms: None,
        };
        assert_eq!(secret_line(&secret), "· STRIPE_TEST_KEY   · not set here");
    }

    /// What Forge ignores in a factory that loads isn't a problem of it.
    #[test]
    fn a_valid_factory_says_what_forge_ignores_in_it() {
        let issue = |message: &str| forge_proto::Issue {
            file: "bots/qa/bot.toml".into(),
            message: message.into(),
        };
        let valid = ValidateResult {
            ok: true,
            factory: Some("acme".into()),
            issues: Vec::new(),
            ignored: vec![issue("`[setup]` is ignored")],
        };
        assert_eq!(
            validated(&valid),
            [
                "✓ acme is valid",
                "! bots/qa/bot.toml: `[setup]` is ignored"
            ]
        );
        let broken = ValidateResult {
            ok: false,
            factory: None,
            issues: vec![issue("no name")],
            ignored: Vec::new(),
        };
        assert_eq!(validated(&broken), ["× bots/qa/bot.toml: no name"]);
    }

    #[test]
    fn the_code_is_linked_under_its_folders_name_or_said_how_after() {
        let code = code_folder("/code/Web App").expect("a name");
        assert_eq!(
            (code.name.as_str(), code.path.as_str()),
            ("web-app", "/code/Web App")
        );
        let unnamed = code_folder("/code/2048").unwrap_err().to_string();
        assert!(
            unnamed.contains("`forge folder link <name> <path>`"),
            "{unnamed}"
        );
        assert!(
            next(None, true).starts_with("next: run `forge` in the folder with your code to talk")
        );
        let unlinked = next(Some("shop"), false);
        assert!(
            unlinked.contains("`forge project change shop --folder <name>`"),
            "{unlinked}"
        );
    }

    /// A new factory has its lead: forged is never asked to add it, and
    /// you're told it's there.
    #[tokio::test]
    async fn the_lead_is_there_with_the_bots_you_name_and_said() {
        let told = "lead is there: it answers your messages that name no bot.";
        for (named, added) in [
            (&["qa"][..], &["qa"][..]),
            (&["qa", "lead"], &["qa"]),
            (&["all"], &["developer", "qa"]),
            (&["lead"], &[]),
        ] {
            let (client, forged) = fake_forged::start(|call| {
                if call.method == method::STARTER_SUGGEST {
                    let bots = ["lead", "developer", "qa"].map(|id| {
                        serde_json::json!({ "id": id, "name": id, "job": "",
                            "permissions": "", "bot_toml": "", "ticked": true })
                    });
                    return fake_forged::ok(call, serde_json::json!({ "bots": bots }));
                }
                let bots = call.params["bots"].clone();
                let bots = serde_json::from_value(bots).expect("bots");
                let answer = forge_proto::StarterAdded {
                    bots,
                    files: Vec::new(),
                };
                fake_forged::ok(call, answer)
            })
            .await;
            let named = named.iter().map(ToString::to_string).collect();
            let said = add_starters(&client, "acme", named).await.expect("added");
            drop(client);
            let calls = forged.calls().await;
            let adds = calls.iter().any(|c| c.method == method::STARTER_ADD);
            assert_eq!(adds, !added.is_empty(), "{calls:?}");
            let says = if adds {
                format!("added {}. {told}", added.join(", "))
            } else {
                told.into()
            };
            assert_eq!(said, says);
        }
    }

    /// Onur's install: the edit that repaired the factory waited, and
    /// reload said only that the problem was still there.
    #[tokio::test]
    async fn a_reload_that_fails_still_looks_for_changes_that_wait() {
        let problem = || {
            let data = [forge_proto::Issue {
                file: "forge.toml".into(),
                message: "unknown field".into(),
            }];
            RpcError::new(code::INVALID_FACTORY, "the factory has 1 problem(s)").with_data(data)
        };
        let (client, forged) = fake_forged::start(move |call| match call.method.as_str() {
            method::FACTORY_RELOAD => encode(&Response::err(Some(call.id), problem())),
            method::APPROVAL_LIST => fake_forged::ok(call, Vec::<ApprovalInfo>::new()),
            other => panic!("not expected: {other}"),
        })
        .await;
        let failed = factory(&client, None, FactoryCommand::Reload).await;
        let why = failed.expect_err("the reload's problem").to_string();
        assert!(why.contains("the factory has 1 problem(s)"), "{why}");
        drop(client);
        let calls = forged.calls().await;
        let methods: Vec<&str> = calls.iter().map(|c| c.method.as_str()).collect();
        assert_eq!(
            methods[1..],
            [method::FACTORY_RELOAD, method::APPROVAL_LIST]
        );
    }
}
