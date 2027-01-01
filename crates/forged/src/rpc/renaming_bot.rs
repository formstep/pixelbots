//! A person's local bot rename: serialize against project and factory edits,
//! reserve both ids, journal the exact file changes, then move the identity.
//! Recovery finishes that same plan before loading any factory configuration.

use super::factory_edit::{blocking, in_force, load, opened, rewrite_from, text_of, trust_yours};
use super::{Failure, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::caller::Caller;
use forge_core::config::{self, Found, MAX_GUARDED};
use forge_proto::{BotRenameParams, BotRenamed, code};
use forge_store::renamed_bots::{self, Pending, Rewrite};
use std::collections::BTreeSet;
use std::path::Path;

/// Rename only through the local human socket, never a paired device.
pub async fn rename(
    daemon: &Daemon,
    p: BotRenameParams,
    by: Caller,
) -> Result<BotRenamed, Failure> {
    if by != Caller::Mac {
        return Err(Failure::new(
            code::FORBIDDEN,
            "rename bots on the Mac that has the factory",
        ));
    }
    let old = id(&p.bot)?;
    let to = id(&p.to)?;
    let host = host(daemon, p.factory.as_deref())?;
    let _projects = host.places.lock().await;
    let _files = host.factory_file.lock().await;
    let loaded = load(daemon, &host, |why| {
        format!("the factory can't be used: {why}")
    })
    .await?;
    let bot = loaded
        .factory
        .bots
        .get(&old)
        .ok_or_else(|| Failure::not_found(format!("there's no bot `{old}`")))?;
    if loaded.factory.bots.contains_key(&to)
        || loaded
            .factory
            .bots
            .values()
            .any(|b| b.config.bot.name.eq_ignore_ascii_case(to.as_str()))
    {
        return Err(Failure::conflict(format!(
            "the bot name `{to}` is taken; choose an unused name"
        )));
    }
    if !host.local.grants(&to).is_empty() {
        return Err(Failure::conflict(format!(
            "`{to}` already has personal grants; choose another name"
        )));
    }
    crate::models::unused_bot(daemon, &host.id, to.as_str())
        .await
        .map_err(|e| Failure::conflict(e.to_string()))?;
    let folder = bot.dir();
    let (parent, _) = crate::inside::folder::parted(&folder);
    let new_folder = format!("{parent}/{to}");
    let (root, old_dir, new_dir, from, new) = (
        host.path.clone(),
        folder.clone(),
        new_folder.clone(),
        old.clone(),
        to.clone(),
    );
    let instructions = loaded
        .factory
        .bots
        .values()
        .filter(|b| !b.instructions_are_settings() && !b.instructions_linked)
        .map(forge_core::config::Bot::instructions_path)
        .collect();
    let plan = blocking("bot rename", move || {
        plan(&root, &old_dir, &new_dir, from, new, instructions)
    })
    .await?;
    // Check every guarded file, including unchanged ones in the old folder.
    // A refused/unseen policy must not accidentally become trusted by rename.
    let root = host.path.clone();
    let guarded = blocking("factory files", move || Ok(config::guarded_files(&root))).await?;
    for (path, _) in guarded {
        let text = text_of(&host, &path).await?;
        in_force(&host, &path, text.as_deref()).await?;
    }
    let no_loads = host.hold_loads().await;
    let pending = plan.clone();
    host.write(daemon.now_ms(), move |tx| renamed_bots::begin(tx, &pending))
        .await?;
    finish(daemon, &host).await.map_err(|why| {
        Failure::conflict(format!(
            "the rename is unfinished: {}; restore the named file to its planned version and restart forged; neither id may start until it finishes",
            why.into_rpc().message
        ))
    })?;
    drop(no_loads);
    load(daemon, &host, |why| {
        format!("the bot was renamed, but the factory can't load: {why}")
    })
    .await?;
    Ok(BotRenamed {
        old: old.to_string(),
        bot: to.to_string(),
        check: vec![
            format!(
                "check project AGENTS.md files and other files outside the factory folder for references to `{old}`; update them to `{to}`"
            ),
            "check linked instruction or skill files by hand; the rename never follows links"
                .into(),
        ],
    })
}

fn id(text: &str) -> Result<Slug, Failure> {
    let slug = Slug::new(text).map_err(|e| Failure::invalid(e.to_string()))?;
    if matches!(slug.as_str(), "you" | "all") {
        return Err(Failure::invalid(format!(
            "`{slug}` is reserved; choose another bot id"
        )));
    }
    Ok(slug)
}

fn plan(
    root: &Path,
    folder: &str,
    new_folder: &str,
    bot: Slug,
    to: Slug,
    instructions: Vec<String>,
) -> Result<Pending, Failure> {
    let (parent, new) = crate::inside::folder::parted(new_folder);
    if opened(root, parent, new_folder)?.has(new) {
        return Err(Failure::conflict(format!(
            "{new_folder} already exists; choose another name"
        )));
    }
    opened(root, folder, folder)?;
    let mut files = Vec::new();
    for (path, found) in config::guarded_files(root) {
        let Found::Bytes(_) = found else {
            return Err(Failure::conflict(format!(
                "{path} is too big to rename safely"
            )));
        };
        let before = read(root, &path)?;
        let after = config::renamed_bot_file(&before, &bot, &to).map_err(Failure::conflict)?;
        if after != before {
            files.push(Rewrite {
                path: moved(&path, folder, new_folder),
                before,
                after,
            });
        }
    }
    // Instructions and skills carry prose references too. Never follow links
    // into another repository or let a rename change any command/permission TOML.
    let mut markdown: BTreeSet<String> = instructions.into_iter().collect();
    for top in ["bots", "skills", "templates", "knowledge"] {
        markdown_under(root, top, &mut markdown)?;
    }
    for path in markdown {
        let before = read(root, &path)?;
        let after = config::renamed_mentions(&before, &bot, &to);
        if after != before {
            files.push(Rewrite {
                path: moved(&path, folder, new_folder),
                before,
                after,
            });
        }
    }
    Ok(Pending {
        bot,
        to,
        folder: folder.into(),
        new_folder: new_folder.into(),
        files,
    })
}

fn moved(path: &str, folder: &str, new_folder: &str) -> String {
    path.strip_prefix(&format!("{folder}/"))
        .map_or_else(|| path.to_string(), |rest| format!("{new_folder}/{rest}"))
}

fn read(root: &Path, path: &str) -> Result<String, Failure> {
    crate::inside::read(root, path, MAX_GUARDED)
        .map_err(|e| Failure::conflict(format!("can't rename references in {path}: {e}")))
}

fn markdown_under(root: &Path, rel: &str, found: &mut BTreeSet<String>) -> Result<(), Failure> {
    let path = root.join(rel);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Failure::conflict(format!("can't read {rel}: {e}"))),
    };
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    if metadata.is_dir() {
        // Open with the same beneath checks as writes before descending.
        opened(root, rel, rel)?;
        let entries = std::fs::read_dir(path)
            .map_err(|e| Failure::conflict(format!("can't list {rel}: {e}")))?;
        for entry in entries {
            let entry = entry.map_err(|e| Failure::conflict(format!("can't list {rel}: {e}")))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                markdown_under(root, &format!("{rel}/{name}"), found)?;
            }
        }
    } else if Path::new(rel)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    {
        found.insert(rel.into());
    }
    Ok(())
}

/// Finish the journal before a startup load, or immediately after reserving
/// the names. A changed file stops recovery, rather than trusting unseen text.
pub(crate) async fn finish(daemon: &Daemon, host: &FactoryHost) -> Result<(), Failure> {
    let Some(plan) = host.store.read(renamed_bots::pending).await? else {
        return Ok(());
    };
    let (root, pending) = (host.path.clone(), plan.clone());
    blocking("bot rename", move || apply(&root, &pending)).await?;
    host.local.rename_bot(&plan.bot, &plan.to)?;
    crate::models::rename_bot(daemon, &host.id, plan.bot.as_str(), plan.to.as_str())
        .await
        .map_err(|e| Failure::conflict(format!("can't move the bot's model pin: {e}")))?;
    host.write_projects(daemon.now_ms(), move |tx| {
        let wrote = plan
            .files
            .iter()
            .map(|f| (f.path.clone(), f.after.clone()))
            .collect::<Vec<_>>();
        let removed = vec![format!("{}/bot.toml", plan.folder)];
        trust_yours(tx, &wrote, &removed)?;
        renamed_bots::finish(tx, &plan)
    })
    .await?;
    Ok(())
}

fn apply(root: &Path, plan: &Pending) -> Result<(), Failure> {
    let (parent, old) = crate::inside::folder::parted(&plan.folder);
    let (_, new) = crate::inside::folder::parted(&plan.new_folder);
    let parent = opened(root, parent, &plan.folder)?;
    if parent.has(old) {
        parent.rename_folder(old, new).map_err(|e| {
            Failure::conflict(format!(
                "can't move {} to {}: {e}",
                plan.folder, plan.new_folder
            ))
        })?;
    } else {
        opened(root, &plan.new_folder, &plan.new_folder)?;
    }
    for file in &plan.files {
        let now = read(root, &file.path)?;
        if now == file.after {
            continue;
        }
        rewrite_from(root, &file.path, Some(&file.before), &file.after)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn params(bot: &str, to: &str) -> BotRenameParams {
        BotRenameParams {
            factory: None,
            bot: bot.into(),
            to: to.into(),
        }
    }

    async fn with_references(daemon: &Daemon, host: &FactoryHost) {
        let writes = [
            (
                "bots/developer/bot.toml",
                "[bot]\nid = 'developer'\nname = 'Developer'\n[permissions]\ncommands = [{rule = 'cargo test …', mode = 'always'}, {rule = 'rm …', mode = 'never'}]\n",
            ),
            (
                "routines/nightly.toml",
                "[routine]\nname = 'nightly'\n[trigger]\non = 'schedule'\nat = '2035-01-01T10:00'\n[action]\nbot = 'developer'\ninstruction = 'Ask @developer'\n[guards]\nskip_if_author = ['developer']\n",
            ),
            (
                "workflows/build.toml",
                "[workflow]\nid = 'build'\nversion = 1\n[[step]]\nkey = 'work'\nkind = 'bot'\nbot = 'developer'\ninstruction = 'Ask @developer'\n",
            ),
            (
                "policies/limits.toml",
                "bots = ['developer']\ncommands = [{rule = 'git push …', mode = 'never'}]\n",
            ),
            ("bots/lead/system.md", "Ask developer, not developer-two."),
            (
                "bots/lead/bot.toml",
                "[bot]\nid = 'lead'\nname = 'Lead'\n[context]\nsystem_prompt = 'instructions.txt'\n",
            ),
            ("bots/lead/instructions.txt", "Ask @developer."),
            (
                "skills/coding/SKILL.md",
                "---\nname: coding\ndescription: Coding\n---\nAsk @developer.",
            ),
        ];
        for (path, text) in writes {
            forge_testkit::write(&host.path, path, text);
        }
        let owned = writes
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect::<Vec<_>>();
        host.write(daemon.now_ms(), move |tx| trust_yours(tx, &owned, &[]))
            .await
            .unwrap();
        host.reload(daemon).await.expect("references load");
    }

    #[tokio::test]
    async fn a_rename_carries_identity_references_history_and_permissions_unchanged() {
        use forge_core::board::Who;
        use forge_core::permissions::{Grant, Mode};
        use forge_store::{cards, memories, messages, projects};
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        with_references(&daemon, &host).await;
        let old = Slug::new("developer").unwrap();
        let to = Slug::new("backend-developer").unwrap();
        let before = host.loaded().unwrap().factory.bots[&old]
            .config
            .permissions
            .clone();
        let face = host.loaded().unwrap().face(&old);
        let grant = Grant::Command {
            rule: "cargo fmt …".into(),
            mode: Mode::Always,
        };
        host.local.grant(&old, grant.clone()).unwrap();
        crate::models::choice(&daemon, &host.id, Some(":model claude sonnet"))
            .await
            .unwrap();
        crate::models::choice(
            &daemon,
            &format!("{}@developer", host.id),
            Some(":model claude opus"),
        )
        .await
        .unwrap();
        host.write(10, |tx| {
            let card = crate::testing::card(tx)?;
            tx.conn().execute("UPDATE cards SET assignee = 'bot:developer', created_by = 'bot:developer' WHERE number = ?1", [card.number])?;
            tx.conn().execute("UPDATE projects SET bots = '[\"developer\",\"lead\"]'", [])?;
            tx.conn().execute("INSERT INTO memories (bot_id, body, created_by, created_at, updated_at) VALUES ('developer', 'valuable', 'bot', 1, 1)", [])?;
            tx.conn().execute("INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at) VALUES ('said', 'all', 'developer', 'bot', 'bot', 'Finished.', 1)", [])?;
            Ok(())
        }).await.unwrap();
        let renamed = rename(
            &daemon,
            params("developer", "backend-developer"),
            Caller::Mac,
        )
        .await
        .unwrap();
        assert_eq!(renamed.bot, "backend-developer");
        let loaded = host.loaded().unwrap();
        assert!(!loaded.factory.bots.contains_key(&old));
        assert_eq!(loaded.factory.bots[&to].config.permissions, before);
        assert_eq!(loaded.face(&to), face);
        assert!(host.local.grants(&old).is_empty());
        assert_eq!(host.local.grants(&to), [grant]);
        assert_eq!(
            crate::models::for_run(&daemon, &host.id, to.as_str())
                .await
                .unwrap()
                .as_deref(),
            Some("opus")
        );
        assert!(
            crate::models::choice(&daemon, &format!("{}@developer", host.id), None)
                .await
                .unwrap()
                .is_none()
        );
        for (path, expected) in [
            ("routines/nightly.toml", "backend-developer"),
            ("workflows/build.toml", "backend-developer"),
            ("policies/limits.toml", "backend-developer"),
            (
                "bots/lead/system.md",
                "Ask backend-developer, not developer-two.",
            ),
            ("skills/coding/SKILL.md", "@backend-developer"),
            ("bots/lead/instructions.txt", "@backend-developer"),
        ] {
            assert!(read(&host.path, path).unwrap().contains(expected), "{path}");
        }
        let to = to.clone();
        host.store
            .read(move |c| {
                let card = cards::get(c, 1)?.unwrap();
                assert_eq!(card.assignee, Some(Who::Bot(to.clone())));
                assert_eq!(card.created_by, Who::Bot(to.clone()));
                assert_eq!(memories::count(c, to.as_str())?, 1);
                assert_eq!(
                    messages::history(c, "all", None, 20)?
                        .iter()
                        .find(|m| m.id == "said")
                        .unwrap()
                        .author,
                    to.as_str()
                );
                assert!(projects::all(c)?.main().bots.contains(&to));
                assert!(renamed_bots::pending(c)?.is_none());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn old_mentions_are_refused_with_the_current_name() {
        let (_home, daemon, _) = crate::testing::forged_with_factory().await;
        rename(
            &daemon,
            params("developer", "backend-developer"),
            Caller::Mac,
        )
        .await
        .unwrap();
        for method in [
            forge_proto::method::CHANNEL_POST,
            forge_proto::method::CHANNEL_PREVIEW,
        ] {
            let post = serde_json::json!({"channel":"all", "text":"@developer look"});
            let error = super::super::handle(&daemon, method, post, Caller::Mac)
                .await
                .unwrap_err()
                .into_rpc();
            assert_eq!(error.code, code::CONFLICT);
            assert!(error.message.contains("now called `backend-developer`"));
        }
    }

    #[tokio::test]
    async fn an_unseen_file_change_is_never_trusted_by_a_rename() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        forge_testkit::write(
            &host.path,
            "bots/developer/bot.toml",
            "[bot]\nid = 'developer'\nname = 'Developer'\n[permissions]\ncommands = [{rule = 'rm …', mode = 'always'}]\n",
        );
        let error = rename(
            &daemon,
            params("developer", "backend-developer"),
            Caller::Mac,
        )
        .await
        .unwrap_err()
        .into_rpc();
        assert_eq!(error.code, code::CONFLICT);
        assert!(host.path.join("bots/developer").is_dir());
        assert!(!host.path.join("bots/backend-developer").exists());
        assert!(
            host.store
                .read(renamed_bots::pending)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn unknown_bots_taken_ids_and_taken_folders_change_nothing() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        for (bot, to, expected) in [
            ("missing", "new", code::NOT_FOUND),
            ("developer", "lead", code::CONFLICT),
            ("developer", "developer", code::CONFLICT),
            ("developer", "you", code::INVALID_PARAMS),
            ("developer", "../bad", code::INVALID_PARAMS),
        ] {
            let error = rename(&daemon, params(bot, to), Caller::Mac)
                .await
                .unwrap_err()
                .into_rpc();
            assert_eq!(error.code, expected, "{bot} -> {to}");
        }
        std::fs::create_dir(host.path.join("bots/new")).unwrap();
        rename(&daemon, params("developer", "new"), Caller::Mac)
            .await
            .expect_err("an existing destination folder is refused");
        assert!(
            host.store
                .read(renamed_bots::pending)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn recovery_after_files_and_grants_moved_finishes_once() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        with_references(&daemon, &host).await;
        let pending = plan(
            &host.path,
            "bots/developer",
            "bots/backend-developer",
            Slug::new("developer").unwrap(),
            Slug::new("backend-developer").unwrap(),
            vec!["bots/lead/instructions.txt".into()],
        )
        .unwrap();
        let p = pending.clone();
        host.write(10, move |tx| renamed_bots::begin(tx, &p))
            .await
            .unwrap();
        apply(&host.path, &pending).unwrap();
        host.local.rename_bot(&pending.bot, &pending.to).unwrap();
        finish(&daemon, &host).await.unwrap();
        finish(&daemon, &host).await.unwrap();
        host.reload(&daemon).await.unwrap();
        assert_eq!(
            host.store.read(renamed_bots::all).await.unwrap(),
            [(pending.bot, pending.to)]
        );
    }

    #[tokio::test]
    async fn recovery_never_trusts_a_file_changed_since_the_plan() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        let pending = plan(
            &host.path,
            "bots/developer",
            "bots/backend-developer",
            Slug::new("developer").unwrap(),
            Slug::new("backend-developer").unwrap(),
            Vec::new(),
        )
        .unwrap();
        let p = pending.clone();
        host.write(10, move |tx| renamed_bots::begin(tx, &p))
            .await
            .unwrap();
        apply(&host.path, &pending).unwrap();
        let file = pending
            .files
            .iter()
            .find(|f| f.path.ends_with("/bot.toml"))
            .unwrap();
        forge_testkit::write(&host.path, &file.path, "unseen text");
        finish(&daemon, &host).await.unwrap_err();
        assert_eq!(
            host.store.read(renamed_bots::pending).await.unwrap(),
            Some(pending.clone())
        );
        let path = file.path.clone();
        let trusted = host
            .store
            .read(move |c| forge_store::factory_files::get(c, &path))
            .await
            .unwrap();
        assert!(trusted.is_none_or(|file| file.trusted.is_none()));
        forge_testkit::write(&host.path, &file.path, &file.after);
        finish(&daemon, &host).await.unwrap();
    }

    #[tokio::test]
    async fn the_lead_can_be_renamed_and_still_leads() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        rename(&daemon, params("lead", "planner"), Caller::Mac)
            .await
            .unwrap();
        assert_eq!(
            host.loaded().unwrap().factory.team().lead.as_str(),
            "planner"
        );
        let text = read(&host.path, "forge.toml").unwrap();
        assert!(text.contains("planner"));
    }

    #[test]
    fn invalid_and_reserved_ids_are_refused() {
        for name in ["", "../bot", "With spaces", "you", "all", "Bot", "x/y"] {
            assert!(id(name).is_err(), "{name}");
        }
    }

    #[test]
    fn folder_moves_never_follow_links_or_replace_existing_names() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("bots/old")).unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), root.path().join("bots/new")).unwrap();
        let parent = opened(root.path(), "bots", "bots").unwrap();
        assert!(parent.rename_folder("old", "new").is_err());
        assert!(parent.rename_folder("old", "../escape").is_err());
        assert!(parent.rename_folder("new", "other").is_err());
        std::fs::remove_file(root.path().join("bots/new")).unwrap();
        std::fs::create_dir(root.path().join("bots/new")).unwrap();
        assert!(parent.rename_folder("old", "new").is_err());
        assert!(root.path().join("bots/old").is_dir());
        assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[tokio::test]
    async fn a_paired_caller_is_refused_before_any_file_or_id_is_read() {
        let (_home, daemon, _) = crate::testing::forged_with_factory().await;
        let p = BotRenameParams {
            factory: None,
            bot: "developer".into(),
            to: "backend-developer".into(),
        };
        let error = rename(&daemon, p, Caller::Phone(1))
            .await
            .unwrap_err()
            .into_rpc();
        assert_eq!(error.code, code::FORBIDDEN);
    }
}
