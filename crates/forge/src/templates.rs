//! A template in words (spec §13.2, ADR 21).
//!
//! The same in `forge template` and in `/install`'s form: what installing
//! it would write, all of it. Every word from the template is text from
//! outside: cleaned of terminal escapes and shown as the template's, never
//! as Forge's.

use crate::text::{clean, closed_up, one_line};
use forge_proto::{TemplateInstalled, TemplatePreview};
use std::path::Path;

/// How a line of a preview reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// What the template is.
    Title,
    /// A heading: Bots, Files.
    Heading,
    /// Forge's own words.
    Plain,
    /// What's said in passing.
    Muted,
    /// What stops it, or wants your attention.
    Warn,
    /// A line of one of the template's files: shown after [`GUTTER`], as
    /// no line of Forge's is.
    File,
}

/// What each line of a template's file is shown after, on every row it
/// takes: so no line of a file can pass for one of Forge's, such as the
/// command that installs what you saw.
pub const GUTTER: &str = "│ ";

/// How much of each file a preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Its path.
    Paths,
    /// Its path, then its text.
    InFull,
}

/// One line of a preview, at its indent in spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub indent: u16,
    pub tone: Tone,
    pub text: String,
}

/// A line at `indent`. One of Forge's holds the template's words with one
/// space between them, so no run of spaces in them can push what follows
/// to a row of its own, as if Forge said it; a file's line is as it is.
fn line(indent: u16, tone: Tone, text: impl Into<String>) -> Line {
    let text = text.into();
    let text = match tone {
        Tone::File => text,
        _ => closed_up(&one_line(&text)).trim().to_string(),
    };
    Line { indent, tone, text }
}

/// Every line of `p`, in order.
///
/// What it is, its bots with their permissions, its channels, skills,
/// automations and MCP needs, then each file, by path or in full, then why
/// it can't be installed, if it can't.
pub fn shown(p: &TemplatePreview, files: Shown) -> Vec<Line> {
    let mut lines = vec![line(0, Tone::Title, heading(p))];
    if !p.description.trim().is_empty() {
        lines.push(line(0, Tone::Plain, one_line(&p.description)));
    }
    let folder = if p.folder.is_empty() {
        String::new()
    } else {
        format!(", folder {}", one_line(&p.folder))
    };
    let from = format!("from {}{folder}, commit {}", one_line(&p.url), p.commit);
    lines.push(line(0, Tone::Muted, from));
    lines.push(line(0, Tone::Plain, ""));
    lines.extend(bots(p));
    let named = |label: &str, names: Vec<String>, after: &str| {
        let names = if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        };
        line(0, Tone::Plain, format!("{label}: {names}{after}"))
    };
    let channels = p.channels.iter().map(|c| format!("#{}", one_line(c)));
    lines.push(named("Channels", channels.collect(), ""));
    let skills = p.skills.iter().map(|s| one_line(s));
    lines.push(named("Skills", skills.collect(), ""));
    let automations: Vec<String> = p.automations.iter().map(|a| one_line(a)).collect();
    let off = if automations.is_empty() {
        ""
    } else {
        " (installed switched off: you switch each on)"
    };
    lines.push(named("Automations", automations, off));
    for need in &p.mcp {
        let server = one_line(&need.server);
        let (tone, text) = if need.in_factory {
            (Tone::Plain, format!("MCP server {server}: in this factory"))
        } else {
            let text = format!(
                "MCP server {server}: not in this factory's mcp/servers.toml; add it, then /connect it"
            );
            (Tone::Warn, text)
        };
        lines.push(line(0, tone, text));
    }
    lines.push(line(0, Tone::Plain, ""));
    lines.push(line(
        0,
        Tone::Heading,
        format!(
            "Files, {} as the template has them (text from outside, not Forge's)",
            p.files.len()
        ),
    ));
    for f in &p.files {
        lines.push(line(0, Tone::Muted, format!("── {}", one_line(&f.path))));
        if files == Shown::InFull {
            for text in clean(&f.text).lines() {
                lines.push(line(2, Tone::File, text));
            }
        }
    }
    if !p.refused.is_empty() {
        lines.push(line(0, Tone::Plain, ""));
        lines.push(line(0, Tone::Warn, "It can't be installed as it is:"));
        for why in &p.refused {
            lines.push(line(2, Tone::Warn, one_line(why)));
        }
    }
    lines
}

/// What it is: its name, version and author.
fn heading(p: &TemplatePreview) -> String {
    let by = if p.author.trim().is_empty() {
        String::new()
    } else {
        format!(", by {}", one_line(&p.author))
    };
    format!(
        "Template {} {}{by}",
        one_line(&p.name),
        one_line(&p.version)
    )
}

/// Each bot, with its permissions and any grant it would have on this Mac.
fn bots(p: &TemplatePreview) -> Vec<Line> {
    let mut lines = vec![line(0, Tone::Heading, format!("Bots, {}", p.bots.len()))];
    for b in &p.bots {
        let about = if b.description.trim().is_empty() {
            String::new()
        } else {
            format!(": {}", one_line(&b.description))
        };
        let who = format!("{} ({}){about}", one_line(&b.id), one_line(&b.name));
        lines.push(line(2, Tone::Plain, who));
        lines.push(line(
            4,
            Tone::Muted,
            "its permissions, as they'd be in force:",
        ));
        for text in clean(&b.permissions).lines() {
            lines.push(line(4, Tone::File, text));
        }
        if !b.grants.is_empty() {
            let kept = format!(
                "and your grants on this Mac for a bot named {}, which it would have too:",
                one_line(&b.id)
            );
            lines.push(line(4, Tone::Warn, kept));
            for g in &b.grants {
                lines.push(line(6, Tone::Warn, one_line(g)));
            }
        }
    }
    lines
}

/// What installing did: the factory's files it wrote, by path.
pub fn installed(done: &TemplateInstalled) -> String {
    let off = if done.switched_off.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = done.switched_off.iter().map(|a| one_line(a)).collect();
        format!(
            " Its automations are off on this Mac until you switch them on: {}.",
            names.join(", ")
        )
    };
    let files: Vec<String> = done.files.iter().map(|f| one_line(f)).collect();
    closed_up(&format!(
        "Installed template {} at {}, writing {}.{off}",
        one_line(&done.name),
        short(&done.commit),
        files.join(", ")
    ))
}

/// A commit's first twelve characters.
pub fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

/// The repository `url` as forged takes it: a path on this Mac made whole
/// from `here` (forged doesn't know where you are) and plain, as
/// `forge.lock` will record it; anything else as it is.
pub fn source(url: &str, here: &Path) -> String {
    let scheme = url.contains("://");
    // `host:path`, as SCP writes it, is a URL (which forged refuses), not
    // a path.
    let host_path = url
        .split('/')
        .next()
        .is_some_and(|first| first.contains(':'));
    if scheme || host_path {
        return url.to_string();
    }
    let whole = here.join(url);
    // A folder that isn't there is forged's to say so about.
    std::fs::canonicalize(&whole)
        .unwrap_or(whole)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests;
