//! Identity references in factory files during a person's bot rename.
//! Permission expressions, command strings, skill ids and other namespaces
//! are not bot ids and are deliberately left byte-for-byte alone.

use crate::Slug;
use toml_edit::{DocumentMut, Item, TableLike, Value};

/// Rewrite only bot-reference fields in an already validated, guarded TOML
/// document. The caller checks trust; no filesystem access happens here.
pub fn renamed_bot_file(text: &str, old: &Slug, new: &Slug) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    if doc
        .get("bot")
        .and_then(Item::as_table_like)
        .and_then(|b| b.get("id"))
        .and_then(Item::as_str)
        == Some(old.as_str())
    {
        doc["bot"]["id"] = toml_edit::value(new.as_str());
        doc["bot"]["name"] = toml_edit::value(new.as_str());
    }
    // An implicit lead must become explicit when that identity moves.
    if doc.contains_key("factory")
        && old.as_str() == "lead"
        && doc
            .get("chat")
            .and_then(Item::as_table_like)
            .and_then(|c| c.get("default_bot"))
            .is_none()
    {
        if !doc.contains_key("chat") {
            doc["chat"] = Item::Table(toml_edit::Table::new());
        }
        doc["chat"]["default_bot"] = toml_edit::value(new.as_str());
    }
    table(doc.as_table_mut(), old, new);
    Ok(doc.to_string())
}

fn table(table: &mut dyn TableLike, old: &Slug, new: &Slug) {
    for (key, item) in table.iter_mut() {
        match key.get() {
            "bot" | "default_bot" if item.as_str() == Some(old.as_str()) => {
                *item = toml_edit::value(new.as_str());
            }
            "bots" | "skip_if_author" => {
                if let Some(array) = item.as_array_mut() {
                    for value in array.iter_mut() {
                        if value.as_str() == Some(old.as_str()) {
                            *value = Value::from(new.as_str());
                        }
                    }
                }
            }
            "instruction" | "description" => {
                if let Some(text) = item.as_str() {
                    let changed = renamed_mentions(text, old, new);
                    if changed != text {
                        *item = toml_edit::value(changed);
                    }
                }
            }
            _ => {}
        }
        if let Some(inner) = item.as_table_like_mut() {
            self::table(inner, old, new);
        } else if let Some(array) = item.as_array_of_tables_mut() {
            for inner in array.iter_mut() {
                self::table(inner, old, new);
            }
        }
    }
}

/// References in prose and instructions, including @ mentions and paths.
/// A bot id is a whole identifier, not a substring of another bot's id.
pub fn renamed_mentions(text: &str, old: &Slug, new: &Slug) -> String {
    let identifier = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let mut changed = String::with_capacity(text.len());
    let mut end = 0;
    for (at, word) in text.match_indices(old.as_str()) {
        if text[..at].chars().next_back().is_some_and(identifier)
            || text[at + word.len()..]
                .chars()
                .next()
                .is_some_and(identifier)
        {
            continue;
        }
        changed.push_str(&text[end..at]);
        changed.push_str(new.as_str());
        end = at + word.len();
    }
    changed.push_str(&text[end..]);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_implicit_lead_becomes_explicit() {
        let text = "[factory]\nid = 'acme'\nname = 'Acme'\nschema_version = 3\n";
        let after = renamed_bot_file(
            text,
            &Slug::new("lead").unwrap(),
            &Slug::new("planner").unwrap(),
        )
        .unwrap();
        let read: super::super::ForgeToml = toml::from_str(&after).unwrap();
        assert_eq!(read.chat.default_bot.unwrap().as_str(), "planner");
    }

    #[test]
    fn references_move_but_permission_rules_and_other_namespaces_never_change() {
        let (old, new) = (
            Slug::new("reviewer").unwrap(),
            Slug::new("code-reviewer").unwrap(),
        );
        let before = "# Keep this comment\n[bot]\nid = 'reviewer'\nname = 'Reviewer'\n[context]\nskills = ['reviewer']\n[permissions]\ncommands = [{ rule = 'reviewer …', mode = 'never' }]\n";
        let after = renamed_bot_file(before, &old, &new).unwrap();
        let before: super::super::BotToml = toml::from_str(before).unwrap();
        let after_bot: super::super::BotToml = toml::from_str(&after).unwrap();
        assert_eq!(after_bot.bot.id, new);
        assert_eq!(after_bot.permissions, before.permissions);
        assert_eq!(after_bot.context, before.context);
        assert!(after.starts_with("# Keep this comment"));
        assert!(after.contains("rule = 'reviewer …'"));
        let refs = "[trigger]\nbot = 'reviewer'\n[guards]\nskip_if_author = ['reviewer', 'reviewer-two']\n[action]\nbot = 'reviewer'\ninstruction = '@reviewer reads it'\n";
        let after: toml::Value =
            toml::from_str(&renamed_bot_file(refs, &old, &new).unwrap()).unwrap();
        assert_eq!(after["trigger"]["bot"].as_str(), Some("code-reviewer"));
        assert_eq!(after["action"]["bot"].as_str(), Some("code-reviewer"));
        assert_eq!(
            after["guards"]["skip_if_author"][0].as_str(),
            Some("code-reviewer")
        );
        assert_eq!(
            after["guards"]["skip_if_author"][1].as_str(),
            Some("reviewer-two")
        );
        assert_eq!(
            renamed_mentions(
                "@reviewer reviewer-two `bots/reviewer/system.md`",
                &old,
                &new
            ),
            "@code-reviewer reviewer-two `bots/code-reviewer/system.md`"
        );
        let policy = "bots = ['reviewer']\ncommands = [{rule = 'reviewer …', mode = 'never'}]\n";
        let after: toml::Value =
            toml::from_str(&renamed_bot_file(policy, &old, &new).unwrap()).unwrap();
        assert_eq!(after["bots"][0].as_str(), Some("code-reviewer"));
        assert_eq!(after["commands"][0]["rule"].as_str(), Some("reviewer …"));
    }
}
