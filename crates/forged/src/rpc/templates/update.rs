//! `template.update` (ADR 26): an installed template brought to a newer
//! commit of its repository. Each of its files is sorted by three hashes
//! (`forge.lock`'s, your copy's, the new commit's): the template's change
//! is taken, yours stays, and where you both changed a file yours stays
//! unless you take the template's by name. Shown first, nothing written;
//! applied only as shown.
//!
//! Applying switches off the routines it adds or changes and drops the
//! memories earlier bots left under the ids of its new ones before it
//! writes anything, then writes and removes files one at a time (each
//! whole), then `forge.lock`, then trusts the guarded files it wrote. A
//! crash between leaves routines off, or files nobody trusted, which the
//! next load asks about; updating again finishes it, since what's written
//! already is the same on both sides.

use super::super::factory_edit::{blocking, in_force, load, opened, rewrite, trust_yours};
use super::super::{Failure, host, loaded, trial};
use super::{Read, in_full, kept_rules, left, lock, read};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::inside::folder::parted;
use crate::new_bots;
use forge_core::Slug;
use forge_core::config::{Bot, Factory, is_guarded};
use forge_core::routine::{Action, Switch};
use forge_core::template::update::{Changed, sort, update_digest};
use forge_core::template::{self, Locked, check_at};
use forge_proto::{
    ChangedBy, TemplateBotChange, TemplateChange, TemplateNewBot, TemplateUpdate,
    TemplateUpdateParams,
};
use forge_store::memories::gone;
use forge_store::routines;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

/// What an update does to the factory, worked out.
struct Plan {
    locked: Locked,
    read: Read,
    /// Your copy's files, by path in the template.
    yours: BTreeMap<String, String>,
    sorted: BTreeMap<String, Changed>,
    take: BTreeSet<String>,
    digest: String,
    /// The template's files the update writes, by path in the template.
    writes: BTreeMap<String, String>,
    /// Your copy's files it removes, by path in the template.
    removes: Vec<String>,
    switched_off: Vec<String>,
    refused: Vec<String>,
    bots: Vec<TemplateBotChange>,
    /// The bots it brings that your copy hasn't.
    new_bots: Vec<TemplateNewBot>,
}

impl Plan {
    fn taken(&self, path: &str, changed: Changed) -> bool {
        match changed {
            Changed::Theirs => true,
            Changed::Yours => false,
            Changed::Both => self.take.contains(path),
        }
    }
}

/// `template.update`.
pub async fn update(daemon: &Daemon, p: TemplateUpdateParams) -> Result<TemplateUpdate, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let applying = match (&p.commit, &p.digest) {
        (None, None) => None,
        (Some(commit), Some(digest)) if p.at.is_none() => {
            if !in_full(commit) {
                return Err(Failure::invalid(
                    "an update takes the commit the preview read, in full",
                ));
            }
            Some((commit.clone(), digest.clone()))
        }
        (Some(_), Some(_)) => {
            return Err(Failure::invalid(
                "an update applied takes the preview's commit, not `at`",
            ));
        }
        _ => {
            return Err(Failure::invalid(
                "an update applied takes the preview's commit and digest, both",
            ));
        }
    };
    if let Some(at) = &p.at {
        check_at(at).map_err(Failure::invalid)?;
    }
    let root = host.path.clone();
    let name = p.name.clone();
    let locked = blocking(template::LOCK, move || lock(&root))
        .await?
        .get(&name)
        .cloned()
        .ok_or_else(|| {
            Failure::not_found(format!(
                "template `{}` isn't installed: forge.lock has no entry for it",
                p.name
            ))
        })?;
    let at = applying
        .as_ref()
        .map(|(c, _)| c.as_str())
        .or(p.at.as_deref());
    // Read before the factory's files are held: no change of yours waits
    // on the network.
    let read = read(daemon, &locked.url, &locked.folder, at).await?;
    if read.name() != locked.name.as_str() {
        return Err(Failure::conflict(format!(
            "{} at {} is the template `{}`, not `{}`: an update keeps a template's name",
            read.source,
            read.commit,
            read.name(),
            locked.name
        )));
    }
    let _one_at_a_time = match applying {
        Some(_) => Some(host.factory_file.lock().await),
        None => None,
    };
    let plan = planned(daemon, &host, locked, read, p.take).await?;
    let Some((commit, digest)) = applying else {
        let (base, base_unread) = base_of(daemon, &plan).await;
        return Ok(shown(&plan, &base, base_unread, Vec::new(), Vec::new()));
    };
    if plan.read.commit != commit || plan.digest != digest {
        return Err(not_as_shown());
    }
    if !plan.refused.is_empty() {
        return Err(Failure::conflict(plan.refused.join("\n")));
    }
    let (written, removed) = applied(daemon, &host, &plan).await?;
    load(daemon, &host, |why| {
        format!(
            "template `{}` is updated, but the factory doesn't load now: {why}",
            plan.locked.name
        )
    })
    .await?;
    Ok(shown(&plan, &BTreeMap::new(), None, written, removed))
}

/// What updating to `read` would do, with the files in `take` taken, and
/// why it can't (in `refused`).
async fn planned(
    daemon: &Daemon,
    host: &FactoryHost,
    locked: Locked,
    read: Read,
    take: Vec<String>,
) -> Result<Plan, Failure> {
    let yours = copy(host, &locked, &read).await?;
    let your_hashes = template::hashes(&yours);
    let sorted = sort(&locked.files, &your_hashes, &read.hashes);
    let take: BTreeSet<String> = take.into_iter().collect();
    let wrong: Vec<String> = take
        .iter()
        .filter(|path| sorted.get(*path) != Some(&Changed::Both))
        .map(|path| {
            format!(
                "`{}` isn't a file you and the template both changed",
                path.escape_default()
            )
        })
        .collect();
    if !wrong.is_empty() {
        return Err(Failure::invalid(format!(
            "{}: only those are taken by name",
            wrong.join("; ")
        )));
    }
    let digest = update_digest(
        (&locked.commit, &locked.files),
        &your_hashes,
        (&read.commit, &read.hashes),
        &take,
    );
    let mut plan = Plan {
        locked,
        read,
        yours,
        sorted,
        take,
        digest,
        writes: BTreeMap::new(),
        removes: Vec::new(),
        switched_off: Vec::new(),
        refused: Vec::new(),
        bots: Vec::new(),
        new_bots: Vec::new(),
    };
    for (path, changed) in &plan.sorted {
        if !plan.taken(path, *changed) {
            continue;
        }
        match plan.read.files.get(path) {
            Some(text) => {
                plan.writes.insert(path.clone(), text.clone());
            }
            None => plan.removes.push(path.clone()),
        }
    }
    checked(daemon, host, &mut plan).await?;
    Ok(plan)
}

/// `plan` with why it can't be applied, and the bots whose permissions it
/// changes, as the factory would load with it.
async fn checked(daemon: &Daemon, host: &FactoryHost, plan: &mut Plan) -> Result<(), Failure> {
    let top = template::top(Some(&plan.locked.name));
    // Loaded first, as forged loads it: a factory that doesn't load gets
    // no update, and a change made outside Forge is asked about by the
    // time it's refused.
    load(daemon, host, |why| {
        format!("the factory can't be used: {why}; fix it first")
    })
    .await?;
    // Forge writes nothing over a change it hasn't asked you about.
    let guarded = plan
        .yours
        .keys()
        .chain(plan.writes.keys())
        .map(|path| format!("{top}{path}"))
        .filter(|rel| is_guarded(rel))
        .collect::<BTreeSet<_>>();
    for rel in guarded {
        let path = rel.strip_prefix(&top).unwrap_or(&rel);
        if let Err(e) = in_force(host, &rel, plan.yours.get(path).map(String::as_str)).await {
            plan.refused.push(e.into_rpc().message);
        }
    }
    // Templates never hold secrets (spec §13.2).
    plan.refused.extend(
        plan.writes
            .iter()
            .filter(|(_, text)| daemon.cfg.secrets.redacted(text) != **text)
            .map(|(path, _)| {
                format!("`{path}` holds what looks like a secret: a template never holds one")
            }),
    );
    let files = plan
        .writes
        .iter()
        .map(|(path, text)| (format!("{top}{path}"), text.clone()))
        .collect();
    let gone = plan
        .removes
        .iter()
        .map(|path| format!("{top}{path}"))
        .collect();
    let (refused, tried) = trial::tried_without(daemon, host, files, gone).await?;
    plan.refused.extend(refused);
    // It loaded above. Were it gone since, each of the template's bots would
    // look new, and lose its memories.
    let before = loaded(host)?;
    let before = &before.factory;
    plan.bots = bots_changed(&plan.locked.name, Some(before), tried.as_ref());
    if let Some(after) = &tried {
        plan.switched_off = changed_routines(plan, after);
        let ids = bots_added(plan, before, after);
        let (root, names, but) = (
            host.path.clone(),
            ids.iter().map(ToString::to_string).collect::<Vec<_>>(),
            plan.locked.name.to_string(),
        );
        let new = names.clone();
        let looked = blocking("bots", move || {
            Ok(new_bots::not_new(&root, &new, Some(&but)))
        });
        plan.refused.extend(looked.await?.err());
        let left = left(host, names).await?;
        let new = ids.into_iter().map(|id| TemplateNewBot {
            grants: kept_rules(host, &id),
            memories: left.get(id.as_str()).copied().unwrap_or(0),
            id: id.to_string(),
        });
        plan.new_bots = new.collect();
    }
    Ok(())
}

/// The template's bots in `after` that `before` hasn't, by id. One that
/// waits for your trust isn't loaded either: `in_force` refused for it.
fn bots_added(plan: &Plan, before: &Factory, after: &Factory) -> Vec<Slug> {
    let its = |b: &&Bot| b.template.as_ref() == Some(&plan.locked.name);
    let had = |id: &Slug| before.bots.contains_key(id);
    let ids = after.bots.values().filter(its).map(|b| &b.config.bot.id);
    ids.filter(|id| !had(id)).cloned().collect()
}

/// The routines, in `after`, that the update adds or changes: the
/// template's whose file it writes, and any (the factory's own too) whose
/// bot is the template's and has its `bot.toml` or `system.md` written.
fn changed_routines(plan: &Plan, after: &Factory) -> Vec<String> {
    let ours = |template: &Option<forge_core::Slug>| template.as_ref() == Some(&plan.locked.name);
    let written = |path: String| plan.writes.contains_key(&path);
    after
        .routines
        .values()
        .filter(|a| {
            let own = ours(&a.template) && written(format!("routines/{}.toml", a.name));
            let bot = match &a.action {
                Action::Bot(bot) => {
                    after.bots.get(bot).is_some_and(|b| ours(&b.template))
                        && (written(format!("bots/{bot}/bot.toml"))
                            || written(format!("bots/{bot}/system.md")))
                }
                Action::Workflow(_) => false,
            };
            own || bot
        })
        .map(|a| a.name.to_string())
        .collect()
}

/// The template's bots whose `[permissions]` differ between `before` and
/// `after`, as they'd be in their `bot.toml`s.
fn bots_changed(
    name: &forge_core::Slug,
    before: Option<&Factory>,
    after: Option<&Factory>,
) -> Vec<TemplateBotChange> {
    let of = |factory: Option<&Factory>| -> BTreeMap<String, String> {
        factory.map_or_else(BTreeMap::new, |f| {
            f.bots
                .values()
                .filter(|b| b.template.as_ref() == Some(name))
                .map(|b| {
                    let rules = toml::to_string(&b.config.permissions).unwrap_or_default();
                    (b.config.bot.id.to_string(), rules)
                })
                .collect()
        })
    };
    let (before, after) = (of(before), of(after));
    let ids: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    ids.into_iter()
        .filter(|id| before.get(*id) != after.get(*id))
        .map(|id| TemplateBotChange {
            id: id.clone(),
            before: before.get(id).cloned().unwrap_or_default(),
            after: after.get(id).cloned().unwrap_or_default(),
        })
        .collect()
}

/// The texts at the locked commit of the files you both changed, or why
/// they can't be read: a text is the base only if its hash is the one
/// `forge.lock` holds for it.
async fn base_of(daemon: &Daemon, plan: &Plan) -> (BTreeMap<String, String>, Option<String>) {
    let both: Vec<&String> = plan
        .sorted
        .iter()
        .filter(|(_, c)| **c == Changed::Both)
        .map(|(path, _)| path)
        .collect();
    if both.is_empty() {
        return (BTreeMap::new(), None);
    }
    let locked = &plan.locked;
    let base = match read(daemon, &locked.url, &locked.folder, Some(&locked.commit)).await {
        Ok(base) => base,
        Err(e) => return (BTreeMap::new(), Some(e.into_rpc().message)),
    };
    let hashes = template::hashes(&base.files);
    let differ: Vec<String> = both
        .iter()
        .filter(|path| hashes.get(**path) != locked.files.get(**path))
        .map(|path| path.escape_default().to_string())
        .collect();
    if differ.is_empty() {
        (base.files, None)
    } else {
        let said = format!(
            "{} at {} isn't what forge.lock holds for {}",
            locked.url,
            locked.commit,
            differ.join(", ")
        );
        (BTreeMap::new(), Some(said))
    }
}

/// Switch off what the update adds or changes, write and remove its files
/// and `forge.lock`, and trust the guarded files written; the factory's
/// files written and removed, by path.
async fn applied(
    daemon: &Daemon,
    host: &FactoryHost,
    plan: &Plan,
) -> Result<(Vec<String>, Vec<String>), Failure> {
    // Loading the factory with the update took a moment: what you saved in
    // your copy meanwhile isn't written over.
    if copy(host, &plan.locked, &plan.read).await? != plan.yours {
        return Err(not_as_shown());
    }
    let off = plan.switched_off.clone();
    let new: Vec<String> = plan.new_bots.iter().map(|b| b.id.clone()).collect();
    host.write(daemon.now_ms(), move |tx| {
        for name in &off {
            routines::switch(tx, name, Switch::Off)?;
        }
        // An earlier bot's memories, before a new one's files are there:
        // `new_bots::forget_memories` says why.
        for id in &new {
            gone::earlier_bots(tx, id)?;
        }
        Ok(())
    })
    .await?;
    let top = template::top(Some(&plan.locked.name));
    let root = host.path.clone();
    let writes: Vec<(String, String)> = plan
        .writes
        .iter()
        .map(|(path, text)| (format!("{top}{path}"), text.clone()))
        .collect();
    let removes: Vec<String> = plan.removes.iter().map(|p| format!("{top}{p}")).collect();
    let locked = template::Locked {
        commit: plan.read.commit.clone(),
        files: plan.read.hashes.clone(),
        ..plan.locked.clone()
    };
    let (w, r) = (writes.clone(), removes.clone());
    blocking(&top, move || {
        let factory = opened(&root, "", template::FOLDER)?;
        for (rel, text) in &w {
            let (folder, name) = parted(rel);
            factory
                .make(folder)
                .map_err(io::Error::from)
                .and_then(|folder| folder.replace(name, text.as_bytes()))
                .map_err(|e| internal(&e))?;
        }
        for rel in &r {
            factory.remove(rel).map_err(|e| internal(&e.into()))?;
        }
        let mut lock = lock(&root)?;
        lock.templates
            .iter_mut()
            .filter(|t| t.name == locked.name)
            .for_each(|t| *t = locked.clone());
        rewrite(&root, template::LOCK, &lock.to_toml())
    })
    .await?;
    let (wrote, gone) = (writes.clone(), removes.clone());
    host.write(daemon.now_ms(), move |tx| trust_yours(tx, &wrote, &gone))
        .await?;
    let mut written: Vec<String> = writes.into_iter().map(|(rel, _)| rel).collect();
    written.push(template::LOCK.to_string());
    Ok((written, removes))
}

fn not_as_shown() -> Failure {
    Failure::conflict("what the update would do isn't what was shown: preview it again")
}

/// Your copy of the installed template `locked`, as [`yours`] reads it,
/// which `read` is a newer commit of.
async fn copy(
    host: &FactoryHost,
    locked: &Locked,
    read: &Read,
) -> Result<BTreeMap<String, String>, Failure> {
    let (root, top) = (host.path.clone(), template::top(Some(&locked.name)));
    let theirs = locked.files.keys().chain(read.hashes.keys());
    let theirs: BTreeSet<String> = theirs.cloned().collect();
    let shown = top.clone();
    blocking(&shown, move || yours(&root, &top, &theirs)).await
}

/// Your copy of the template, `top` in the factory at `root`: each file by
/// its path in the template. A name starting with `.` is skipped unless
/// the template has a file there, at the commit installed or the new one
/// (`theirs`, by path): a template may hold one, but a `.DS_Store` or
/// Forge's own `.….forge-new` isn't yours. A link or a file Forge can't
/// read is refused.
fn yours(
    root: &Path,
    top: &str,
    theirs: &BTreeSet<String>,
) -> Result<BTreeMap<String, String>, Failure> {
    let folder = root.join(top);
    opened(root, top.trim_end_matches('/'), top)?;
    let mut files = BTreeMap::new();
    let mut folders = vec![String::new()];
    while let Some(within) = folders.pop() {
        let entries = std::fs::read_dir(folder.join(&within)).map_err(|e| internal(&e))?;
        for entry in entries {
            let entry = entry.map_err(|e| internal(&e))?;
            let Some(file) = entry.file_name().to_str().map(str::to_string) else {
                return Err(Failure::conflict(format!(
                    "{top}{within}: a name that isn't UTF-8; Forge won't update the template"
                )));
            };
            let path = format!("{within}{file}");
            let the_templates = |p: &String| *p == path || p.starts_with(&format!("{path}/"));
            if file.starts_with('.') && !theirs.iter().any(the_templates) {
                continue;
            }
            let kind = entry.file_type().map_err(|e| internal(&e))?;
            if kind.is_dir() {
                folders.push(format!("{path}/"));
                continue;
            }
            if files.len() >= template::MAX_FILES {
                return Err(Failure::conflict(format!(
                    "{top} holds more than {} files; Forge won't update it",
                    template::MAX_FILES
                )));
            }
            let rel = format!("{top}{path}");
            let text = match crate::inside::read(root, &rel, template::MAX_FILE) {
                Ok(text) => text,
                Err(ReadError::NotPlain) => {
                    return Err(Failure::conflict(format!(
                        "{rel} isn't a plain file in the factory folder; Forge won't update \
                         the template"
                    )));
                }
                Err(e) => return Err(Failure::conflict(format!("can't read {rel}: {e}"))),
            };
            files.insert(path, text);
        }
    }
    Ok(files)
}

fn internal(e: &io::Error) -> Failure {
    Failure::internal(format!("can't write the template: {e}"))
}

/// The update as a client gets it.
fn shown(
    plan: &Plan,
    base: &BTreeMap<String, String>,
    base_unread: Option<String>,
    written: Vec<String>,
    removed: Vec<String>,
) -> TemplateUpdate {
    let files = plan
        .sorted
        .iter()
        .map(|(path, changed)| TemplateChange {
            path: path.clone(),
            by: match changed {
                Changed::Theirs => ChangedBy::Theirs,
                Changed::Yours => ChangedBy::Yours,
                Changed::Both => ChangedBy::Both,
            },
            taken: plan.taken(path, *changed),
            base: (*changed == Changed::Both)
                .then(|| base.get(path).cloned())
                .flatten(),
            yours: plan.yours.get(path).cloned(),
            theirs: plan.read.files.get(path).cloned(),
        })
        .collect();
    let applied = !written.is_empty();
    TemplateUpdate {
        name: plan.locked.name.to_string(),
        url: plan.locked.url.clone(),
        folder: plan.locked.folder.clone(),
        from: plan.locked.commit.clone(),
        to: plan.read.commit.clone(),
        digest: plan.digest.clone(),
        files,
        bots: plan.bots.clone(),
        new_bots: plan.new_bots.clone(),
        switched_off: plan.switched_off.clone(),
        base_unread,
        refused: plan.refused.clone(),
        applied,
        written,
        removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::forged_with_factory;
    use forge_core::template::{Source, TEMPLATE_TOML, TemplateToml};

    const ABOUT: &str = "[template]\nname = \"retro\"\nauthor = \"a\"\nversion = \"0.1.0\"\n\
                         description = \"d\"\n";
    const NOTES: &str = "skills/retro/notes.md";

    fn files(notes: &str) -> BTreeMap<String, String> {
        let skill = "---\nname: retro\ndescription: d\n---\n";
        [
            (TEMPLATE_TOML, ABOUT),
            ("skills/retro/SKILL.md", skill),
            (NOTES, notes),
        ]
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .into()
    }

    /// What you save in your copy after the update is worked out, and
    /// before it's written, isn't lost: nothing is written, and the update
    /// is to be shown again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_saved_while_an_update_is_applied_isnt_written_over() {
        let (_home, daemon, host) = forged_with_factory().await;
        let (old, new) = (files("Old."), files("New."));
        for (path, text) in &old {
            forge_testkit::write(&host.path, &format!("templates/retro/{path}"), text);
        }
        let about = TemplateToml::parse(ABOUT, env!("CARGO_PKG_VERSION")).expect("a template");
        let locked = Locked {
            name: about.template.name.clone(),
            url: "https://example.com/retro".into(),
            folder: String::new(),
            commit: "a".repeat(40),
            files: template::hashes(&old),
        };
        let mut lock = template::ForgeLock::default();
        lock.templates.push(locked.clone());
        forge_testkit::write(&host.path, template::LOCK, &lock.to_toml());
        let read = || Read {
            source: Source::parse(&locked.url).expect("an address"),
            folder: String::new(),
            commit: "b".repeat(40),
            about: about.clone(),
            hashes: template::hashes(&new),
            files: new.clone(),
            theirs: BTreeMap::new(),
        };
        let plan = || planned(&daemon, &host, locked.clone(), read(), Vec::new());
        let notes = || std::fs::read_to_string(host.path.join("templates/retro").join(NOTES));

        let made = plan().await.expect("a plan");
        assert_eq!(made.refused, Vec::<String>::new());
        forge_testkit::write(&host.path, &format!("templates/retro/{NOTES}"), "Yours.");
        let refused = applied(&daemon, &host, &made).await.expect_err("saved");
        assert!(refused.into_rpc().message.contains("preview it again"));
        assert_eq!(notes().unwrap(), "Yours.");

        forge_testkit::write(&host.path, &format!("templates/retro/{NOTES}"), "Old.");
        let made = plan().await.expect("a plan");
        applied(&daemon, &host, &made).await.expect("applied");
        assert_eq!(notes().unwrap(), "New.");
    }
}
