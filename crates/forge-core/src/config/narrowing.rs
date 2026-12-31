//! Narrowing a bot's permissions before it's installed (spec §13.2, "adjust
//! permissions (`p`)"; ADR 21): what you change may only take away.
//!
//! Each change is read as the rules decide (`RuleSet`): a `never` wins
//! wherever it's written, an `always` of the bot's allows what no `never`
//! covers, and anything else is asked about. So a mode may only move
//! toward `never`; the sandbox only toward `always`; an `env` name or a
//! secret's command may only go; a `never` rule may not go, though one
//! that covers more may take its place; and an `always` rule may stay,
//! go, or give way to one that covers less. An `ask` rule decides nothing
//! an `always` doesn't, so it may come or go. Anything wider is said, and
//! nothing is changed.

use super::bot_rules;
use super::schema::{BotToml, CommandRuleToml, McpRuleToml, PermissionsSection, Sandbox};
use crate::board::BoardAction;
use crate::permissions::{Action, BotsRule, CommandRule, Mode, ProjectsRule, RuleSource, Verdict};
use crate::run::FileOp;

/// How `now` would let a bot do more than `was`, each said; empty if it
/// lets it do nothing more.
pub fn widenings(was: &PermissionsSection, now: &PermissionsSection) -> Vec<String> {
    let mut wider = Vec::new();
    for name in now.env.iter().filter(|n| !was.env.contains(n)) {
        wider.push(format!("env `{name}` would be passed to its commands"));
    }
    if held(now.sandbox) < held(was.sandbox) {
        wider.push(format!(
            "sandbox `{}` holds fewer of its commands than `{}`",
            sandbox_name(now.sandbox),
            sandbox_name(was.sandbox)
        ));
    }
    decided(was, now, &mut wider);
    for (name, before, after) in [
        ("git.read", was.git.read, now.git.read),
        ("git.write", was.git.write, now.git.write),
        ("git.push", was.git.push, now.git.push),
        ("git.hooks", was.git.hooks, now.git.hooks),
    ] {
        if mode_rank(after) > mode_rank(before) {
            wider.push(format!(
                "{name} would be `{}`, not `{}`",
                mode_name(after),
                mode_name(before)
            ));
        }
    }
    if (was.projects, now.projects) == (ProjectsRule::Never, ProjectsRule::Ask) {
        wider.push("projects would be `ask`, not `never`".into());
    }
    if (was.bots, now.bots) == (BotsRule::Never, BotsRule::Ask) {
        wider.push("bots would be `ask`, not `never`".into());
    }
    commands(&was.commands, &now.commands, &mut wider);
    mcp(&was.mcp, &now.mcp, &mut wider);
    for grant in &now.secrets {
        let Some(had) = was.secrets.iter().find(|g| g.name == grant.name) else {
            wider.push(format!("secret `{}` would be given to it", grant.name));
            continue;
        };
        for command in grant.commands.iter().filter(|c| !had.commands.contains(c)) {
            wider.push(format!(
                "secret `{}` would be given to `{command}`",
                grant.name
            ));
        }
    }
    wider
}

/// Files and the board, as the rules decide each action. Their rules are
/// read without the command rules, which [`commands`] reads (and says of
/// any that doesn't read).
fn decided(was: &PermissionsSection, now: &PermissionsSection, wider: &mut Vec<String>) {
    let rules = |p: &PermissionsSection| {
        let without = PermissionsSection {
            commands: Vec::new(),
            ..p.clone()
        };
        bot_rules(&without)
    };
    let (Ok(before), Ok(after)) = (rules(was), rules(now)) else {
        return wider.push("its rules can't be read without its commands".into());
    };
    let actions = FileOp::ALL
        .iter()
        .map(|&op| Action::File(op))
        .chain(BoardAction::ALL.iter().map(|&a| Action::Board(a)));
    for action in actions {
        let (b, a) = (before.decide(action).verdict, after.decide(action).verdict);
        if verdict_rank(a) > verdict_rank(b) {
            wider.push(format!(
                "{action} would be {}, not {}",
                verdict_name(a),
                verdict_name(b)
            ));
        }
    }
}

/// Command rules: every `never` still covered by one, and every `always`
/// covered by one the template has.
fn commands(was: &[CommandRuleToml], now: &[CommandRuleToml], wider: &mut Vec<String>) {
    let parse = |r: &CommandRuleToml| CommandRule::parse(&r.rule, r.mode, RuleSource::Bot);
    let mut after = Vec::new();
    for r in now {
        match parse(r) {
            Ok(rule) => after.push(rule),
            Err(e) => wider.push(e.to_string()),
        }
    }
    // One of the template's that doesn't read is no `never` to drop.
    let mut before = Vec::new();
    for r in was {
        match parse(r) {
            Ok(rule) => before.push(rule),
            Err(e) => wider.push(format!("the template's own rules don't read: {e}")),
        }
    }
    for never in before.iter().filter(|r| r.mode == Mode::Never) {
        if !after
            .iter()
            .any(|r| r.mode == Mode::Never && covers(r, never))
        {
            wider.push(format!("command `{}` would no longer be never", never.text));
        }
    }
    for always in after.iter().filter(|r| r.mode == Mode::Always) {
        if !before
            .iter()
            .any(|r| r.mode == Mode::Always && covers(r, always))
        {
            wider.push(format!(
                "command `{}` would be always, which the template's rules don't allow",
                always.text
            ));
        }
    }
}

/// Whether every command `rule` matches, `wide` matches too.
fn covers(wide: &CommandRule, rule: &CommandRule) -> bool {
    wide.narrower(rule)
        .is_some_and(|n| n.words == rule.words && n.prefix == rule.prefix)
}

/// MCP rules, as command rules: a rule with no `tools` covers every tool.
fn mcp(was: &[McpRuleToml], now: &[McpRuleToml], wider: &mut Vec<String>) {
    let covers = |wide: &McpRuleToml, rule: &McpRuleToml| {
        wide.server == rule.server
            && (wide.tools.is_empty()
                || (!rule.tools.is_empty() && rule.tools.iter().all(|t| wide.tools.contains(t))))
    };
    let tools = |r: &McpRuleToml| {
        if r.tools.is_empty() {
            "every tool".to_string()
        } else {
            r.tools.join(", ")
        }
    };
    for never in was.iter().filter(|r| r.mode == Mode::Never) {
        if !now
            .iter()
            .any(|r| r.mode == Mode::Never && covers(r, never))
        {
            wider.push(format!(
                "mcp `{}` ({}) would no longer be never",
                never.server,
                tools(never)
            ));
        }
    }
    for always in now.iter().filter(|r| r.mode == Mode::Always) {
        if !was
            .iter()
            .any(|r| r.mode == Mode::Always && covers(r, always))
        {
            wider.push(format!(
                "mcp `{}` ({}) would be always, which the template's rules don't allow",
                always.server,
                tools(always)
            ));
        }
    }
}

/// Whether `now`, the `bot.toml` at `path` as you changed it, is taken in
/// place of `was`.
///
/// It's taken if it reads as it is ([`crate::template::check_text`],
/// [`crate::template::check_toml`]) and only narrows `was` ([`narrowed`]).
/// If not, why, each line starting with `path`'s bot.
pub fn taken(path: &str, was: &str, now: &str) -> Result<(), Vec<String>> {
    use crate::template::{MAX_FILE, check_text, check_toml};
    let why = if now.len() as u64 > MAX_FILE {
        vec![format!("bot.toml is over {} MB", MAX_FILE >> 20)]
    } else if let Some(why) = check_text(path, now).or_else(|| check_toml(path, now)) {
        vec![why]
    } else {
        match narrowed(was, now) {
            Ok(()) => return Ok(()),
            Err(wider) => wider,
        }
    };
    let bot = path.split('/').nth(1).unwrap_or(path);
    Err(why.into_iter().map(|w| format!("{bot}: {w}")).collect())
}

/// Whether `now`, a template bot's `bot.toml` as you changed it, only
/// narrows `was`, the template's: the same file but for `[permissions]`,
/// which let the bot do nothing more. If not, each way it differs.
pub fn narrowed(was: &str, now: &str) -> Result<(), Vec<String>> {
    let before: BotToml = toml::from_str(was).map_err(|e| {
        vec![format!(
            "the template's bot.toml doesn't read: {}",
            e.message()
        )]
    })?;
    let after: BotToml =
        toml::from_str(now).map_err(|e| vec![format!("bot.toml: {}", e.message())])?;
    let same_but_permissions = BotToml {
        permissions: before.permissions.clone(),
        ..after.clone()
    };
    if same_but_permissions != before {
        return Err(vec![
            "only its [permissions] may change here; the rest is the template's".into(),
        ]);
    }
    let wider = widenings(&before.permissions, &after.permissions);
    if wider.is_empty() { Ok(()) } else { Err(wider) }
}

/// How many of a bot's commands a sandbox mode holds.
fn held(s: Sandbox) -> u8 {
    match s {
        Sandbox::Never => 0,
        Sandbox::Automated => 1,
        Sandbox::Always => 2,
    }
}

fn sandbox_name(s: Sandbox) -> &'static str {
    match s {
        Sandbox::Never => "never",
        Sandbox::Automated => "automated",
        Sandbox::Always => "always",
    }
}

fn mode_rank(m: Mode) -> u8 {
    match m {
        Mode::Never => 0,
        Mode::Ask => 1,
        Mode::Always => 2,
    }
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Never => "never",
        Mode::Ask => "ask",
        Mode::Always => "always",
    }
}

fn verdict_rank(v: Verdict) -> u8 {
    match v {
        Verdict::Deny => 0,
        Verdict::Ask => 1,
        Verdict::Allow => 2,
    }
}

fn verdict_name(v: Verdict) -> &'static str {
    match v {
        Verdict::Deny => "denied",
        Verdict::Ask => "asked about",
        Verdict::Allow => "allowed",
    }
}

#[cfg(test)]
mod tests;
