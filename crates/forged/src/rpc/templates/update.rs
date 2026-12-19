//! `template.update` (ADR 26): an installed template brought to a newer
//! commit of its repository. Each of its files is sorted by three hashes
//! (`forge.lock`'s, your copy's, the new commit's): the template's change
//! is taken, yours stays, and where you both changed a file yours stays
//! unless you take the template's by name. Shown first, nothing written;
//! applied only as shown.
//!
//! Applying switches off the automations it adds or changes before it
//! writes anything, then writes and removes files one at a time (each
//! whole), then `forge.lock`, then trusts the guarded files it wrote. A
//! crash between leaves automations off, or files nobody trusted, which the
//! next load asks about; updating again finishes it, since what's written
//! already is the same on both sides.

use super::super::factory_edit::{blocking, first, in_force, inside, replace};
use super::super::{Failure, host, trial};
use super::{Read, conflict, internal, invalid, lock, read};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside::ReadError;
use crate::setups;
use forge_core::automation::{Action, Switch};
use forge_core::config::{Factory, is_guarded};
use forge_core::template::update::{Changed, sort, update_digest};
use forge_core::template::{self, Locked, check_at};
use forge_core::trust::{TrustSource, Version};
use forge_proto::{
    ChangedBy, TemplateBotChange, TemplateChange, TemplateUpdate, TemplateUpdateParams, code,
};
use forge_store::{automations, factory_files};
use std::collections::{BTreeMap, BTreeSet};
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
    /// Bots it adds that have a setup, which waits for you (ADR 23).
    setups: Vec<String>,
    refused: Vec<String>,
    bots: Vec<TemplateBotChange>,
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
            let full =
                matches!(commit.len(), 40 | 64) && commit.bytes().all(|b| b.is_ascii_hexdigit());
            if !full {
                return Err(invalid(
                    "an update takes the commit the preview read, in full".into(),
                ));
            }
            Some((commit.clone(), digest.clone()))
        }
        (Some(_), Some(_)) => {
            return Err(invalid(
                "an update applied takes the preview's commit, not `at`".into(),
            ));
        }
        _ => {
            return Err(invalid(
                "an update applied takes the preview's commit and digest, both".into(),
            ));
        }
    };
    if let Some(at) = &p.at {
        check_at(at).map_err(invalid)?;
    }
    let root = host.path.clone();
    let name = p.name.clone();
    let locked = blocking(template::LOCK, move || lock(&root))
        .await?
        .get(&name)
        .cloned()
        .ok_or_else(|| {
            Failure::new(
                code::NOT_FOUND,
                format!(
                    "template `{}` isn't installed: forge.lock has no entry for it",
                    p.name
                ),
            )
        })?;
    let at = applying
        .as_ref()
        .map(|(c, _)| c.as_str())
        .or(p.at.as_deref());
    // Read before the factory's files are held: no change of yours waits
    // on the network.
    let read = read(daemon, &locked.url, &locked.folder, at).await?;
    if read.name() != locked.name.as_str() {
        return Err(conflict(format!(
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
        return Err(conflict(
            "what the update would do isn't what was shown: preview it again".into(),
        ));
    }
    if !plan.refused.is_empty() {
        return Err(conflict(plan.refused.join("\n")));
    }
    let (written, removed) = applied(daemon, &host, &plan).await?;
    if let Err(issues) = host.reload(daemon).await {
        return Err(conflict(format!(
            "template `{}` is updated, but the factory doesn't load now: {}",
            plan.locked.name,
            first(&issues)
        )));
    }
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
    let root = host.path.clone();
    let top = template::top(Some(&locked.name));
    let folder = top.clone();
    let theirs: BTreeSet<String> = locked
        .files
        .keys()
        .chain(read.hashes.keys())
        .cloned()
        .collect();
    let yours = blocking(&top, move || yours(&root, &folder, &theirs)).await?;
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
        return Err(invalid(format!(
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
        setups: Vec::new(),
        refused: Vec::new(),
        bots: Vec::new(),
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
    host.reload(daemon).await.map_err(|issues| {
        conflict(format!(
            "the factory can't be used: {}; fix it first",
            first(&issues)
        ))
    })?;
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
    let before = host.loaded().ok();
    let before = before.as_ref().map(|l| &l.factory);
    plan.bots = bots_changed(&plan.locked.name, before, tried.as_ref());
    if let Some(after) = &tried {
        plan.switched_off = changed_automations(plan, after);
        plan.setups = before.map_or_else(Vec::new, |b| setups::added(b, after));
    }
    Ok(())
}

/// The automations, in `after`, that the update adds or changes: the
/// template's whose file it writes, and any (the factory's own too) whose
/// bot is the template's and has its `bot.toml` or `system.md` written.
fn changed_automations(plan: &Plan, after: &Factory) -> Vec<String> {
    let ours = |template: &Option<forge_core::Slug>| template.as_ref() == Some(&plan.locked.name);
    let written = |path: String| plan.writes.contains_key(&path);
    after
        .automations
        .values()
        .filter(|a| {
            let own = ours(&a.template) && written(format!("automations/{}.toml", a.name));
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
    let (off, wait) = (plan.switched_off.clone(), plan.setups.clone());
    host.write(daemon.now_ms(), move |tx| {
        for name in &off {
            automations::switch(tx, name, Switch::Off)?;
        }
        for bot in &wait {
            forge_store::setups::wait_for(tx, bot)?;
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
        inside(&root, &root.join(template::FOLDER), template::FOLDER)?;
        for (rel, text) in &w {
            trial::folders_in(&root, rel).map_err(|e| internal(&e))?;
            let folder = Path::new(rel)
                .parent()
                .map_or_else(|| root.clone(), |f| root.join(f));
            inside(&root, &folder, rel)?;
            replace(&root, rel, text.as_bytes()).map_err(|e| internal(&e))?;
        }
        for rel in &r {
            trial::remove_in(&root, rel).map_err(|e| internal(&e))?;
        }
        let mut lock = lock(&root)?;
        lock.templates
            .iter_mut()
            .filter(|t| t.name == locked.name)
            .for_each(|t| *t = locked.clone());
        replace(&root, template::LOCK, lock.to_toml().as_bytes()).map_err(|e| internal(&e))
    })
    .await?;
    let trusted: Vec<(String, Option<Vec<u8>>)> = writes
        .iter()
        .map(|(rel, text)| (rel.clone(), Some(text.clone().into_bytes())))
        .chain(removes.iter().map(|rel| (rel.clone(), None)))
        .filter(|(rel, _)| is_guarded(rel))
        .collect();
    host.write(daemon.now_ms(), move |tx| {
        for (rel, bytes) in trusted {
            match bytes {
                Some(bytes) => {
                    factory_files::trust(tx, &rel, &Version::new(bytes), TrustSource::You)?;
                }
                None => factory_files::forget(tx, &rel, TrustSource::You)?,
            }
        }
        Ok(())
    })
    .await?;
    let mut written: Vec<String> = writes.into_iter().map(|(rel, _)| rel).collect();
    written.push(template::LOCK.to_string());
    Ok((written, removes))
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
    inside(root, &folder, top)?;
    let mut files = BTreeMap::new();
    let mut folders = vec![String::new()];
    while let Some(within) = folders.pop() {
        let entries = std::fs::read_dir(folder.join(&within)).map_err(|e| internal(&e))?;
        for entry in entries {
            let entry = entry.map_err(|e| internal(&e))?;
            let Some(file) = entry.file_name().to_str().map(str::to_string) else {
                return Err(conflict(format!(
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
                return Err(conflict(format!(
                    "{top} holds more than {} files; Forge won't update it",
                    template::MAX_FILES
                )));
            }
            let rel = format!("{top}{path}");
            let text = match crate::inside::read(root, &rel, template::MAX_FILE) {
                Ok(text) => text,
                Err(ReadError::NotPlain) => {
                    return Err(conflict(format!(
                        "{rel} isn't a plain file in the factory folder; Forge won't update \
                         the template"
                    )));
                }
                Err(e) => return Err(conflict(format!("can't read {rel}: {e}"))),
            };
            files.insert(path, text);
        }
    }
    Ok(files)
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
        switched_off: plan.switched_off.clone(),
        setups: plan.setups.clone(),
        base_unread,
        refused: plan.refused.clone(),
        applied,
        written,
        removed,
    }
}
