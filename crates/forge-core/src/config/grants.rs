//! Keeping a grant in a bot's `bot.toml` (spec §8.4, "always, shared with
//! the team"): the file's new text with the rule added under
//! `[permissions]`, so what was there keeps its layout and comments. The
//! new text must read back as the old `bot.toml` with this grant added and
//! nothing else changed, or nothing is changed. Writing the file is the
//! daemon's.

use super::schema::{BotToml, CommandRuleToml};
use crate::permissions::{Grant, Mode, RuleSet};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// Why a grant can't be kept in a `bot.toml`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GrantError {
    /// The rules in force can't keep it ([`RuleSet::cant_keep`]): a
    /// `never` from anywhere, or a factory policy that asks each time.
    #[error("{0}")]
    CantKeep(String),
    /// The file as it is now says `never` for this, though the rules it
    /// was loaded with didn't: never wins (spec §8.3), so the grant would
    /// change nothing.
    #[error("bot.toml says never for {0}; change that by hand if you mean it")]
    Never(String),
    /// The file doesn't read, or wouldn't read back as it should.
    #[error("bot.toml can't be changed by Forge ({0}); edit it by hand")]
    Broken(String),
}

/// `text`, a `bot.toml`, with `grant` kept in its `[permissions]`, if
/// `rules`, the bot's rules in force, can keep it. A grant it already has
/// gives the text back as it was.
pub fn grant_in_bot_toml(text: &str, grant: &Grant, rules: &RuleSet) -> Result<String, GrantError> {
    if let Some(why) = rules.cant_keep(grant) {
        return Err(GrantError::CantKeep(why));
    }
    let before: BotToml = toml::from_str(text).map_err(|e| broken(e.message()))?;
    let expected = with_grant(&before, grant)?;
    if expected == before {
        return Ok(text.to_string());
    }
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| broken(e.message()))?;
    let permissions = doc
        .entry("permissions")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| broken("`permissions` isn't a table"))?;
    match grant {
        Grant::Command { rule, mode } => add_command(permissions, rule, *mode)?,
        Grant::Files { op, mode } => set_mode(permissions, "files", op.as_str(), *mode)?,
        Grant::Board { action, mode } => set_mode(permissions, "board", action.as_str(), *mode)?,
    }
    reads_back(doc.to_string(), &expected)
}

/// `after`, if it reads back as `expected` and nothing else.
fn reads_back(after: String, expected: &BotToml) -> Result<String, GrantError> {
    let read: BotToml = toml::from_str(&after).map_err(|e| broken(e.message()))?;
    if read != *expected {
        return Err(broken("the change would read back differently"));
    }
    Ok(after)
}

/// `before` with `grant` in its permissions, as it should read back.
fn with_grant(before: &BotToml, grant: &Grant) -> Result<BotToml, GrantError> {
    let mut after = before.clone();
    let p = &mut after.permissions;
    match grant {
        Grant::Command { rule, mode } => {
            let same = |c: &&CommandRuleToml| c.rule == *rule;
            if p.commands
                .iter()
                .find(same)
                .is_some_and(|c| c.mode == Mode::Never)
            {
                return Err(GrantError::Never(format!("`{rule}`")));
            }
            if !p
                .commands
                .iter()
                .any(|c| c.rule == *rule && c.mode == *mode)
            {
                p.commands.push(CommandRuleToml {
                    rule: rule.clone(),
                    mode: *mode,
                });
            }
        }
        Grant::Files { op, mode } => {
            let slot = match op {
                crate::run::FileOp::Read => &mut p.files.read,
                crate::run::FileOp::Write => &mut p.files.write,
                crate::run::FileOp::Delete => &mut p.files.delete,
            };
            if *slot == Mode::Never {
                return Err(GrantError::Never(format!("files.{op}")));
            }
            *slot = *mode;
        }
        Grant::Board { action, mode } => {
            let slot = match action {
                crate::board::BoardAction::CreateCard => &mut p.board.create_card,
                crate::board::BoardAction::Comment => &mut p.board.comment,
            };
            if *slot == Some(Mode::Never) {
                return Err(GrantError::Never(format!("board.{action}")));
            }
            *slot = Some(*mode);
        }
    }
    Ok(after)
}

/// A command rule added to `commands`, in the form the list already has.
fn add_command(permissions: &mut dyn TableLike, rule: &str, mode: Mode) -> Result<(), GrantError> {
    let mut entry = InlineTable::new();
    entry.insert("rule", rule.into());
    entry.insert("mode", mode_name(mode).into());
    match permissions.get_mut("commands") {
        None => {
            let mut list = Array::new();
            list.push(entry);
            permissions.insert("commands", Item::Value(Value::Array(list)));
        }
        Some(Item::Value(Value::Array(list))) => list.push(entry),
        Some(Item::ArrayOfTables(tables)) => tables.push(entry.into_table()),
        Some(_) => return Err(broken("`permissions.commands` isn't a list")),
    }
    Ok(())
}

/// `key` set to `mode` in the table `name` (`files`, `board`), inline or
/// not, made if it's missing.
fn set_mode(
    permissions: &mut dyn TableLike,
    name: &str,
    key: &str,
    mode: Mode,
) -> Result<(), GrantError> {
    let table = permissions
        .entry(name)
        .or_insert(Item::Value(Value::InlineTable(InlineTable::new())))
        .as_table_like_mut()
        .ok_or_else(|| broken(&format!("`permissions.{name}` isn't a table")))?;
    table.insert(key, Item::Value(mode_name(mode).into()));
    Ok(())
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Always => "always",
        Mode::Ask => "ask",
        Mode::Never => "never",
    }
}

fn broken(why: &str) -> GrantError {
    GrantError::Broken(why.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardAction;
    use crate::run::FileOp;

    const BOT: &str = "[bot]\nid = \"qa\"\nname = \"QA\"\n";

    /// No rules in force: only the file can say never.
    fn none() -> RuleSet {
        RuleSet::default()
    }

    fn command(rule: &str) -> Grant {
        Grant::Command {
            rule: rule.into(),
            mode: Mode::Always,
        }
    }

    #[test]
    fn a_command_rule_is_added_keeping_the_files_layout() {
        let text = format!(
            "{BOT}\n# What qa may run.\n[permissions]\ncommands = [\n  {{ rule = \"cargo test\", mode = \"always\" }}, # tests\n]\n"
        );
        let after = grant_in_bot_toml(&text, &command("npx playwright test …"), &none()).unwrap();
        assert!(after.contains("# What qa may run."), "{after}");
        assert!(after.contains("# tests"), "{after}");
        let read: BotToml = toml::from_str(&after).unwrap();
        let rules: Vec<&str> = read
            .permissions
            .commands
            .iter()
            .map(|c| c.rule.as_str())
            .collect();
        assert_eq!(rules, ["cargo test", "npx playwright test …"]);
    }

    #[test]
    fn permissions_are_made_where_there_are_none() {
        let after = grant_in_bot_toml(BOT, &command("cargo test"), &none()).unwrap();
        let read: BotToml = toml::from_str(&after).unwrap();
        assert_eq!(read.permissions.commands.len(), 1);

        let after = grant_in_bot_toml(
            BOT,
            &Grant::Files {
                op: FileOp::Delete,
                mode: Mode::Always,
            },
            &none(),
        )
        .unwrap();
        let read: BotToml = toml::from_str(&after).unwrap();
        assert_eq!(read.permissions.files.delete, Mode::Always);

        let after = grant_in_bot_toml(
            BOT,
            &Grant::Board {
                action: BoardAction::Comment,
                mode: Mode::Always,
            },
            &none(),
        )
        .unwrap();
        let read: BotToml = toml::from_str(&after).unwrap();
        assert_eq!(read.permissions.board.comment, Some(Mode::Always));
    }

    #[test]
    fn a_list_of_tables_gets_a_table_and_a_table_gets_a_key() {
        let text = format!(
            "{BOT}\n[permissions.files]\nread = \"always\"\n\n[[permissions.commands]]\nrule = \"ls\"\nmode = \"always\"\n"
        );
        let after = grant_in_bot_toml(&text, &command("cargo test"), &none()).unwrap();
        let after = grant_in_bot_toml(
            &after,
            &Grant::Files {
                op: FileOp::Write,
                mode: Mode::Always,
            },
            &none(),
        )
        .unwrap();
        let read: BotToml = toml::from_str(&after).unwrap();
        assert_eq!(read.permissions.commands.len(), 2);
        assert_eq!(read.permissions.files.read, Mode::Always);
        assert_eq!(read.permissions.files.write, Mode::Always);
    }

    #[test]
    fn text_that_reads_back_as_anything_else_is_never_given_back() {
        let expected: BotToml = toml::from_str(BOT).unwrap();
        assert_eq!(reads_back(BOT.into(), &expected), Ok(BOT.into()));
        for other in [
            format!("{BOT}[permissions]\ncommands = [{{ rule = \"rm …\", mode = \"always\" }}]\n"),
            BOT.replace("QA", "Mallory"),
            "[bot\n".into(),
        ] {
            assert!(
                matches!(
                    reads_back(other.clone(), &expected),
                    Err(GrantError::Broken(_))
                ),
                "{other}"
            );
        }
    }

    #[test]
    fn a_grant_it_has_changes_nothing() {
        let text =
            format!("{BOT}\n[permissions]\ncommands = [{{ rule = \"ls\", mode = \"always\" }}]\n");
        assert_eq!(
            grant_in_bot_toml(&text, &command("ls"), &none()).unwrap(),
            text
        );
    }

    /// The rules in force come first: a `never` from anywhere, or a factory
    /// policy that asks each time, keeps the grant out of every file.
    #[test]
    fn a_grant_the_rules_in_force_cant_keep_is_never_written() {
        use crate::permissions::{CommandRule, RuleSource};
        let capped = RuleSet {
            commands: vec![
                CommandRule::parse("curl …", Mode::Ask, RuleSource::FactoryPolicy).unwrap(),
                CommandRule::parse("rm …", Mode::Never, RuleSource::Bot).unwrap(),
            ],
            ..RuleSet::default()
        };
        assert_eq!(
            grant_in_bot_toml(BOT, &command("curl https://x"), &capped),
            Err(GrantError::CantKeep(
                "a factory policy asks each time for `curl https://x`".into()
            ))
        );
        assert_eq!(
            grant_in_bot_toml(BOT, &command("rm -rf x"), &capped),
            Err(GrantError::CantKeep(
                "a rule says never for `rm -rf x`".into()
            ))
        );
    }

    #[test]
    fn never_wins_and_a_broken_file_is_left_alone() {
        let text = format!(
            "{BOT}\n[permissions]\ncommands = [{{ rule = \"rm …\", mode = \"never\" }}]\nfiles = {{ delete = \"never\" }}\nboard = {{ comment = \"never\" }}\n"
        );
        assert_eq!(
            grant_in_bot_toml(&text, &command("rm …"), &none()),
            Err(GrantError::Never("`rm …`".into()))
        );
        assert!(matches!(
            grant_in_bot_toml(
                &text,
                &Grant::Files {
                    op: FileOp::Delete,
                    mode: Mode::Always
                },
                &none()
            ),
            Err(GrantError::Never(_))
        ));
        assert!(matches!(
            grant_in_bot_toml(
                &text,
                &Grant::Board {
                    action: BoardAction::Comment,
                    mode: Mode::Always
                },
                &none()
            ),
            Err(GrantError::Never(_))
        ));
        for bad in [
            "[bot\n",
            "[bot]\nid = \"qa\"\nname = \"QA\"\npermissions = 3\n",
            "[bot]\nid = \"qa\"\nname = \"QA\"\n[permissions]\ncommands = 3\n",
        ] {
            assert!(
                matches!(
                    grant_in_bot_toml(bad, &command("ls"), &none()),
                    Err(GrantError::Broken(_))
                ),
                "{bad}"
            );
        }
    }
}
