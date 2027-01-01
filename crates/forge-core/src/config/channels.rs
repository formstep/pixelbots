//! `channels.toml`, which a factory has no more, nor a template (ADR 46):
//! what bots talk about together is a project, and every one is in the lead's
//! chat, `all` in such a file.
//! One that's left is refused with the commands that make each of its
//! channels a project: under the channel's name, so its messages are the
//! project's, with its bots, and its instructions as what it's about.

use super::read::read_text;
use super::{Issue, guarded_files};
use crate::chat::LEAD_CHAT;
use crate::ids::Slug;
use crate::{project, template};
use serde::Deserialize;
use std::fmt::Write as _;
use std::path::Path;

pub(super) const FILE: &str = "channels.toml";

/// A default bot is read past, as any key that isn't one of these: the lead
/// answers in every project.
#[derive(Deserialize)]
struct ChannelsToml {
    #[serde(default, rename = "channel")]
    channels: Vec<ChannelToml>,
}

#[derive(Deserialize)]
struct ChannelToml {
    name: Slug,
    /// Every bot, if none is listed.
    #[serde(default)]
    members: Vec<Slug>,
    instructions: Option<String>,
}

/// The projects of a factory that has some: one that's registered.
#[derive(Debug, Clone, Copy)]
pub struct Made<'a> {
    pub names: &'a [Slug],
    /// The folder the main one works in, as what was asked in a channel did.
    pub folder: Option<&'a Slug>,
}

/// What's wrong with each `channels.toml` under `root` that lists more than
/// `all`, the factory's own and its templates'.
///
/// They're read as they are on disk, whatever version of them was trusted.
/// `made` is `None` if the factory isn't registered yet.
pub fn left_channels(root: &Path, made: Option<Made<'_>>) -> Vec<Issue> {
    let templates = super::load::folders(&root.join(template::FOLDER));
    let of_templates = templates
        .iter()
        .map(|name| format!("{}/{name}/{FILE}", template::FOLDER));
    std::iter::once(FILE.to_string())
        .chain(of_templates)
        .filter_map(|file| {
            let message = said(root, &file, made)?;
            Some(Issue { file, message })
        })
        .collect()
}

fn said(root: &Path, file: &str, made: Option<Made<'_>>) -> Option<String> {
    let path = root.join(file);
    path.symlink_metadata().ok()?;
    let delete = if file == FILE {
        "delete the file"
    } else {
        "delete the file and its line in forge.lock"
    };
    let read = read_text(&path, super::MAX_GUARDED).map_err(|e| e.to_string());
    let next = match read.and_then(|text| commands(root, &text, made)) {
        Ok(commands) if commands.is_empty() => return None,
        Ok(commands) if made.is_some() => format!(
            "make each a project with {}, then {delete}",
            commands.join(" and ")
        ),
        // A factory forged doesn't serve can't be given projects yet.
        Ok(commands) => format!(
            "{delete}, and once the factory is registered, make each a project with {}; add \
             `--folder` for the folder its bots work in",
            commands.join(" and ")
        ),
        Err(why) => format!(
            "this one can't be read ({why}); make each of its channels a project with `pixelbots \
             project new --help`, then {delete}"
        ),
    };
    Some(format!(
        "isn't read any more: a project has the chat, and every bot is in the lead's; {next}"
    ))
}

/// The command that makes each channel in `text` but `all` a project, or
/// changes the one that's there under its name.
///
/// What's in the file goes into a command you may run as it's printed: a
/// name is a [`Slug`], and its instructions are quoted, with nothing in
/// them you wouldn't see.
fn commands(root: &Path, text: &str, made: Option<Made<'_>>) -> Result<Vec<String>, String> {
    let file: ChannelsToml = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let bots = bots(root);
    let mut commands = Vec::new();
    for channel in file.channels {
        if channel.name.as_str() == LEAD_CHAT {
            continue;
        }
        // A project can't be called as a bot is: that one's old messages
        // stay where they are.
        let name = if bots.contains(&channel.name) {
            format!("{}-chat", channel.name)
        } else {
            channel.name.to_string()
        };
        let is_there = made.is_some_and(|m| m.names.iter().any(|n| n.as_str() == name));
        let members = if channel.members.is_empty() {
            &bots
        } else {
            &channel.members
        };
        let members: Vec<&str> = members.iter().map(Slug::as_str).collect();
        let mut command = format!(
            "pixelbots project {} {name} --bots {}",
            if is_there { "change" } else { "new" },
            members.join(",")
        );
        if let Some(about) = &channel.instructions {
            let about = project::about(about).map_err(|why| format!("#{}: {why}", channel.name))?;
            let _ = write!(command, " --about '{}'", about.replace('\'', r"'\''"));
        }
        if let Some(folder) = made.and_then(|m| m.folder).filter(|_| !is_there) {
            let _ = write!(command, " --folder {folder}");
        }
        commands.push(format!("`{command}`"));
    }
    Ok(commands)
}

/// The bots whose files are there, the factory's own and its templates'.
fn bots(root: &Path) -> Vec<Slug> {
    let files = guarded_files(root);
    let ids = files.keys().filter_map(|file| {
        let (dir, id) = file.strip_suffix("/bot.toml")?.rsplit_once('/')?;
        (dir == "bots" || dir.ends_with("/bots")).then(|| Slug::new(id).ok())?
    });
    let mut bots: Vec<Slug> = ids.collect();
    bots.sort();
    bots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Verified, load_factory, load_factory_with};

    const ALL: &str = "[[channel]]\nname = \"all\"\ndefault_bot = \"lead\"\n";
    const OPS: &str = "\n[[channel]]\nname = \"ops\"\nmembers = [\"developer\"]\n\
                       default_bot = \"developer\"\ninstructions = \"What's `down`, and why.\"\n";
    const OPEN: &str = "\n[[channel]]\nname = \"open\"\n";

    fn slugs(names: &[&str]) -> Vec<Slug> {
        names
            .iter()
            .map(|n| Slug::new(*n).expect("a slug"))
            .collect()
    }

    /// What's said of the testkit's factory with `text` as its file, where
    /// `names` are its projects.
    fn said_of(text: &str, names: Option<&[&str]>) -> Vec<String> {
        let dir = forge_testkit::temp_factory();
        forge_testkit::write(dir.path(), FILE, text);
        let folder = Slug::new("shop").expect("a slug");
        let names = names.map(slugs);
        let made = names.as_deref().map(|names| Made {
            names,
            folder: Some(&folder),
        });
        let issues = left_channels(dir.path(), made);
        issues.into_iter().map(|issue| issue.message).collect()
    }

    #[test]
    fn each_channel_is_made_a_project_by_a_command() {
        let text = format!("{ALL}{OPS}{OPEN}");
        assert_eq!(
            said_of(&text, Some(&["shop"])),
            [
                "isn't read any more: a project has the chat, and every bot is in the lead's; \
                 make each a project with `pixelbots project new ops --bots developer --about 'What'\\''s \
                 `down`, and why.' --folder shop` and `pixelbots project new open --bots \
                 developer,lead --folder shop`, then delete the file"
            ]
        );
        // One that's there keeps the folder it has.
        let there = said_of(&text, Some(&["shop", "open"])).concat();
        assert!(
            there.contains("`pixelbots project change open --bots developer,lead`"),
            "{there}"
        );
        let unregistered = said_of(OPEN, None).concat();
        assert!(
            unregistered.ends_with(
                "in the lead's; delete the file, and once the factory is registered, make each a \
                 project with `pixelbots project new open --bots developer,lead`; add `--folder` \
                 for the folder its bots work in"
            ),
            "{unregistered}"
        );
    }

    /// `all` needs no file, and one that says no more loses nothing.
    #[test]
    fn a_file_that_lists_only_all_is_left_alone() {
        for text in ["", ALL] {
            assert_eq!(said_of(text, Some(&["shop"])), [] as [&str; 0], "{text:?}");
        }
    }

    #[test]
    fn a_channel_called_as_a_bot_is_gets_another_name() {
        let text = "[[channel]]\nname = \"developer\"\nmembers = [\"developer\"]\n";
        let said = said_of(text, Some(&["shop"])).concat();
        assert!(
            said.contains("project new developer-chat --bots developer"),
            "{said}"
        );
    }

    /// The commands are for you to run as they're printed: nothing in the
    /// file gets into one that isn't what it reads as.
    #[test]
    fn what_a_command_cant_hold_is_said_without_one() {
        let about = |text: &str| format!("[[channel]]\nname = \"x\"\ninstructions = \"{text}\"\n");
        for (text, why) in [
            ("[[channel]\n".to_string(), "can't be read ("),
            (
                "[[channel]]\nname = \"x; rm -rf ~\"\n".into(),
                "not a valid",
            ),
            (about("a\\u202eb"), "#x: "),
            (about("a\\u001b[2Jb"), "#x: "),
        ] {
            let said = said_of(&text, Some(&["shop"])).concat();
            assert!(said.contains(why), "{said}");
            assert!(!said.contains("--bots"), "{said}");
        }
        let quoted = said_of(&about("'; rm -rf ~; '"), Some(&["shop"])).concat();
        assert!(
            quoted.contains(r"--about ''\''; rm -rf ~; '\'''"),
            "{quoted}"
        );
    }

    #[test]
    fn a_templates_own_is_refused_too() {
        let dir = forge_testkit::temp_factory();
        let file = "templates/retro/channels.toml";
        forge_testkit::write(dir.path(), file, OPEN);
        let issues = left_channels(dir.path(), None);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].file, file);
        let next = "delete the file and its line in forge.lock";
        assert!(issues[0].message.contains(next), "{issues:?}");
    }

    /// On disk is enough, though nobody trusted it, and gone from disk is
    /// gone, though somebody did.
    #[test]
    fn a_factory_is_refused_while_the_file_is_there() {
        let dir = forge_testkit::temp_factory();
        let mut verified: Verified = guarded_files(dir.path())
            .into_iter()
            .filter_map(|(rel, found)| match found {
                crate::config::Found::Bytes(bytes) => Some((rel, bytes)),
                crate::config::Found::TooBig(_) => None,
            })
            .collect();
        load_factory_with(dir.path(), &verified).expect("it loads");
        forge_testkit::write(dir.path(), FILE, OPS);
        let refused = [
            load_factory(dir.path()),
            load_factory_with(dir.path(), &verified),
        ];
        for refused in refused.map(|loaded| loaded.expect_err("refused")) {
            assert_eq!(refused.len(), 1, "{refused:?}");
            assert_eq!(refused[0].file, FILE);
        }
        verified.insert(FILE.into(), OPS.as_bytes().to_vec());
        std::fs::remove_file(dir.path().join(FILE)).expect("deleted");
        load_factory_with(dir.path(), &verified).expect("it loads again");
    }
}
