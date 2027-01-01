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
        match item {
            Item::Table(inner) => self::table(inner, old, new),
            Item::ArrayOfTables(array) => {
                for inner in array.iter_mut() {
                    self::table(inner, old, new);
                }
            }
            Item::Value(value) => nested(value, old, new),
            Item::None => {}
        }
    }
}

fn nested(value: &mut Value, old: &Slug, new: &Slug) {
    match value {
        Value::InlineTable(inner) => table(inner, old, new),
        Value::Array(array) => {
            for value in array.iter_mut() {
                nested(value, old, new);
            }
        }
        _ => {}
    }
}

/// Only explicit mentions and an inline code span containing exactly the id
/// are certain prose references. Front matter, URLs and code blocks stay put.
pub fn renamed_mentions(text: &str, old: &Slug, new: &Slug) -> String {
    let front = front_matter_end(text);
    let certain = |at: usize| {
        let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
        at >= front
            && !in_url(text, at)
            && forge_text::code::indentation(&text[line..]).1 < forge_text::code::SET_IN
    };
    let mut edits = forge_text::mention_spans(text)
        .into_iter()
        .filter(|(at, name)| *name == old.as_str() && certain(at.start))
        .map(|(at, _)| (at, format!("@{new}")))
        .collect::<Vec<_>>();
    // The shared Markdown reader owns quoted/list fences and inline code.
    // Only a whole inline span containing the id is a proven reference.
    for at in forge_text::code::spans(text) {
        let code = &text[at.clone()];
        let ticks = code.bytes().take_while(|b| *b == b'`').count();
        if ticks > 0
            && ticks < 3
            && code.len() == old.as_str().len() + 2 * ticks
            && code[ticks..code.len() - ticks] == *old.as_str()
            && code.ends_with(&"`".repeat(ticks))
            && certain(at.start)
        {
            let marks = "`".repeat(ticks);
            edits.push((at, format!("{marks}{new}{marks}")));
        }
    }
    edits.sort_by_key(|(at, _)| at.start);
    let mut changed = String::with_capacity(text.len());
    let mut end = 0;
    for (at, replacement) in edits {
        changed.push_str(&text[end..at.start]);
        changed.push_str(&replacement);
        end = at.end;
    }
    changed.push_str(&text[end..]);
    changed
}

fn front_matter_end(text: &str) -> usize {
    if !text
        .lines()
        .next()
        .is_some_and(|line| matches!(line, "---" | "+++"))
    {
        return 0;
    }
    let mut end = 0;
    for (number, line) in text.split_inclusive('\n').enumerate() {
        end += line.len();
        if number > 0 && matches!(line.trim(), "---" | "..." | "+++") {
            return end;
        }
    }
    text.len()
}

fn in_url(text: &str, at: usize) -> bool {
    let start = text[..at]
        .rmatch_indices(char::is_whitespace)
        .next()
        .map_or(0, |(i, space)| i + space.len());
    let end = text[at..]
        .find(char::is_whitespace)
        .map_or(text.len(), |i| at + i);
    let token = &text[start..end];
    token.contains("://") || token.starts_with("www.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_changes_only_certain_references() {
        let old = Slug::new("developer").unwrap();
        let new = Slug::new("backend-developer").unwrap();
        let text = "---\nname: developer\ndescription: '@developer'\n---\nAsk @developer and `developer`, not developer or developer-two.\nhttps://developer.apple.com/@developer https://site/`developer`\n```rust\n@developer `developer`\n```\n    @developer\n`bots/developer/system.md` `call @developer`\n";
        assert_eq!(
            renamed_mentions(text, &old, &new),
            "---\nname: developer\ndescription: '@developer'\n---\nAsk @backend-developer and `backend-developer`, not developer or developer-two.\nhttps://developer.apple.com/@developer https://site/`developer`\n```rust\n@developer `developer`\n```\n    @developer\n`bots/developer/system.md` `call @developer`\n"
        );
    }

    #[test]
    fn quoted_and_list_code_blocks_and_toml_front_matter_are_untouched() {
        let old = Slug::new("developer").unwrap();
        let new = Slug::new("backend-developer").unwrap();
        for text in [
            "> ```\n> @developer `developer`\n> ```\n",
            "- ~~~\n  @developer `developer`\n  ~~~\n",
            "+++\nname = 'developer'\ndescription = '@developer'\n+++\n",
        ] {
            assert_eq!(renamed_mentions(text, &old, &new), text);
        }
        assert_eq!(
            renamed_mentions("Ask\u{2003}@developer", &old, &new),
            "Ask\u{2003}@backend-developer"
        );
    }

    #[test]
    fn inline_workflow_steps_move_as_well_as_tables() {
        let text = "step = [{ key = 'work', kind = 'bot', bot = 'developer', instruction = 'Ask @developer' }]\n[workflow]\nid = 'build'\nversion = 1\n";
        let after = renamed_bot_file(
            text,
            &Slug::new("developer").unwrap(),
            &Slug::new("backend-developer").unwrap(),
        )
        .unwrap();
        let doc: toml::Value = toml::from_str(&after).unwrap();
        assert_eq!(doc["step"][0]["bot"].as_str(), Some("backend-developer"));
        assert_eq!(
            doc["step"][0]["instruction"].as_str(),
            Some("Ask @backend-developer")
        );
    }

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
            "@code-reviewer reviewer-two `bots/reviewer/system.md`"
        );
        let policy = "bots = ['reviewer']\ncommands = [{rule = 'reviewer …', mode = 'never'}]\n";
        let after: toml::Value =
            toml::from_str(&renamed_bot_file(policy, &old, &new).unwrap()).unwrap();
        assert_eq!(after["bots"][0].as_str(), Some("code-reviewer"));
        assert_eq!(after["commands"][0]["rule"].as_str(), Some("reviewer …"));
    }
}
