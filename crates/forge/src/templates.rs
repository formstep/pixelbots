//! A template in words (spec §13.2, ADR 21).
//!
//! What installing it would write, all of it. Every word from the template is
//! text from outside: cleaned of terminal escapes and shown as the
//! template's, never as Forge's.

use crate::text::{clean, closed_up, one_line, short};
use forge_proto::{
    ChangedBy, TemplateChange, TemplateInstalled, TemplateNewBot, TemplatePreview, TemplateUpdate,
};
use std::path::Path;

/// Whose words a line of a preview is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Forge,
    /// A line of one of the template's files: shown after [`GUTTER`], as
    /// no line of Pixelbots’ is.
    File,
}

/// What each line of a template's file is shown after, on every row it
/// takes: so no line of a file can pass for one of Pixelbots’, such as the
/// command that installs what you saw.
pub const GUTTER: &str = "│ ";

/// One line of a preview, at its indent in spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub indent: u16,
    pub whose: Whose,
    pub text: String,
}

/// A line at `indent`. One of Pixelbots’ holds the template's words with one
/// space between them, so no run of spaces in them can push what follows
/// to a row of its own, as if Pixelbots said it; a file's line is as it is.
fn line(indent: u16, whose: Whose, text: impl Into<String>) -> Line {
    let text = text.into();
    let text = match whose {
        Whose::File => text,
        Whose::Forge => closed_up(&one_line(&text)).trim().to_string(),
    };
    Line {
        indent,
        whose,
        text,
    }
}

/// Every line of `p`, in order.
///
/// What it is, its bots with their permissions, its skills, routines
/// and MCP needs, then each file in full, then why it can't be installed, if
/// it can't.
pub fn shown(p: &TemplatePreview) -> Vec<Line> {
    let mut lines = vec![line(0, Whose::Forge, heading(p))];
    if !p.description.trim().is_empty() {
        lines.push(line(0, Whose::Forge, one_line(&p.description)));
    }
    let folder = if p.folder.is_empty() {
        String::new()
    } else {
        format!(", folder {}", one_line(&p.folder))
    };
    let from = format!("from {}{folder}, commit {}", one_line(&p.url), p.commit);
    lines.push(line(0, Whose::Forge, from));
    lines.push(line(0, Whose::Forge, ""));
    lines.extend(bots(p));
    let named = |label: &str, names: Vec<String>, after: &str| {
        let names = if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        };
        line(0, Whose::Forge, format!("{label}: {names}{after}"))
    };
    let skills = p.skills.iter().map(|s| one_line(s));
    lines.push(named("Skills", skills.collect(), ""));
    let routines: Vec<String> = p.routines.iter().map(|a| one_line(a)).collect();
    let off = if routines.is_empty() {
        ""
    } else {
        " (installed switched off: you switch each on)"
    };
    lines.push(named("Routines", routines, off));
    for need in &p.mcp {
        let server = one_line(&need.server);
        let text = if need.in_factory {
            format!("MCP server {server}: in this factory")
        } else {
            format!(
                "MCP server {server}: not in this factory's mcp/servers.toml; add it, then \
                 connect it with `pixelbots mcp connect`"
            )
        };
        lines.push(line(0, Whose::Forge, text));
    }
    lines.push(line(0, Whose::Forge, ""));
    lines.push(line(
        0,
        Whose::Forge,
        format!(
            "Files, {} as the template has them (text from outside, not Pixelbots’)",
            p.files.len()
        ),
    ));
    for f in &p.files {
        lines.push(line(0, Whose::Forge, format!("── {}", one_line(&f.path))));
        for text in clean(&f.text).lines() {
            lines.push(line(2, Whose::File, text));
        }
    }
    if !p.refused.is_empty() {
        lines.push(line(0, Whose::Forge, ""));
        lines.push(line(0, Whose::Forge, "It can't be installed as it is:"));
        for why in &p.refused {
            lines.push(line(2, Whose::Forge, one_line(why)));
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

/// Each bot, numbered if there are several, with its permissions (and
/// what you narrowed in them), any grant it would have on this Mac and how
/// many memories of an earlier bot go.
fn bots(p: &TemplatePreview) -> Vec<Line> {
    let mut lines = vec![line(0, Whose::Forge, format!("Bots, {}", p.bots.len()))];
    for (i, b) in p.bots.iter().enumerate() {
        let about = if b.description.trim().is_empty() {
            String::new()
        } else {
            format!(": {}", one_line(&b.description))
        };
        let nth = if p.bots.len() > 1 {
            format!("{}. ", i + 1)
        } else {
            String::new()
        };
        let who = format!("{nth}{} ({}){about}", one_line(&b.id), one_line(&b.name));
        lines.push(line(2, Whose::Forge, who));
        let yours = clean(&b.permissions);
        if let Some(theirs) = b.narrowed_from.as_deref().map(clean) {
            narrowed(&theirs, &yours, &mut lines);
        } else {
            let said = "its permissions, as they'd be in force:";
            lines.push(line(4, Whose::Forge, said));
            for text in yours.lines() {
                lines.push(line(4, Whose::File, text));
            }
        }
        left_behind(&b.id, &b.grants, b.memories, "install", &mut lines);
    }
    lines
}

/// What an earlier bot of a new one's id left: the rules the new one would
/// have, and the memories that go when you `do_it`.
fn left_behind(id: &str, grants: &[String], memories: u32, do_it: &str, lines: &mut Vec<Line>) {
    if !grants.is_empty() {
        let kept = format!(
            "and your grants on this Mac for a bot named {}, which it would have too:",
            one_line(id)
        );
        lines.push(line(4, Whose::Forge, kept));
        for g in grants {
            lines.push(line(6, Whose::Forge, one_line(g)));
        }
    }
    let (memories, go) = match memories {
        0 => return,
        1 => ("1 memory".to_string(), "goes"),
        n => (format!("{n} memories"), "go"),
    };
    let said = format!(
        "{memories} of an earlier bot named {} {go} when you {do_it}: the new one starts with \
         none",
        one_line(id)
    );
    lines.push(line(4, Whose::Forge, said));
}

/// A bot's permissions as you narrowed them: each line the template's
/// (`−`), yours (`+`) or both, or both in full where they're too long to
/// set side by side.
fn narrowed(theirs: &str, yours: &str, lines: &mut Vec<Line>) {
    let Some(diff) = diff(theirs, yours) else {
        lines.push(line(
            4,
            Whose::Forge,
            "its permissions, as you narrowed them:",
        ));
        lines.extend(yours.lines().map(|l| line(4, Whose::File, l)));
        lines.push(line(
            4,
            Whose::Forge,
            "the template's own, which you narrowed:",
        ));
        lines.extend(theirs.lines().map(|l| line(4, Whose::File, l)));
        return;
    };
    let said = "its permissions, as you narrowed them (− the template's, + yours):";
    lines.push(line(4, Whose::Forge, said));
    for (mark, text) in diff {
        lines.push(line(4, Whose::File, format!("{mark} {text}")));
    }
}

/// `theirs` and `yours`, line by line: `−` before a line only the
/// template's has, `+` before one only yours has, a space before one both
/// have. `None` past a million pairs of lines.
fn diff<'a>(theirs: &'a str, yours: &'a str) -> Option<Vec<(char, &'a str)>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (theirs.lines().collect(), yours.lines().collect());
    if a.len().saturating_mul(b.len()) > 1 << 20 {
        return None;
    }
    // `same[i][j]`: the most lines `a[i..]` and `b[j..]` have in common,
    // in order.
    let mut same = vec![vec![0_u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            same[i][j] = if a[i] == b[j] {
                same[i + 1][j + 1] + 1
            } else {
                same[i + 1][j].max(same[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push((' ', a[i]));
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || same[i + 1][j] >= same[i][j + 1]) {
            out.push(('−', a[i]));
            i += 1;
        } else {
            out.push(('+', b[j]));
            j += 1;
        }
    }
    Some(out)
}

/// Every line of the update `u` (ADR 26), in order.
///
/// What it brings, the bots whose permissions change, the routines it
/// switches off, each file one of you changed (in full, or as it changes),
/// then why it can't be applied, if it can't.
pub fn updated(u: &TemplateUpdate) -> Vec<Line> {
    let folder = if u.folder.is_empty() {
        String::new()
    } else {
        format!(", folder {}", one_line(&u.folder))
    };
    let mut lines = vec![
        line(
            0,
            Whose::Forge,
            format!(
                "Update template {} from {} to {}",
                one_line(&u.name),
                short(&u.from),
                short(&u.to)
            ),
        ),
        line(
            0,
            Whose::Forge,
            format!("from {}{folder}, commit {}", one_line(&u.url), u.to),
        ),
        line(0, Whose::Forge, ""),
    ];
    if u.files.is_empty() && u.from == u.to {
        let said = "Nothing to update: your copy is the template's.";
        lines.push(line(0, Whose::Forge, said));
    } else if u.files.is_empty() {
        let said = format!(
            "Your copy has the template's changes already: applying only pins forge.lock to {}.",
            short(&u.to)
        );
        lines.push(line(0, Whose::Forge, said));
    }
    for bot in &u.bots {
        let said = format!(
            "{}'s permissions change (− now, + after):",
            one_line(&bot.id)
        );
        lines.push(line(0, Whose::Forge, said));
        as_changed(&bot.before, &bot.after, 4, &mut lines);
    }
    let from_before = |bot: &&TemplateNewBot| !bot.grants.is_empty() || bot.memories > 0;
    for bot in u.new_bots.iter().filter(from_before) {
        lines.push(line(
            0,
            Whose::Forge,
            format!("{} is new:", one_line(&bot.id)),
        ));
        left_behind(&bot.id, &bot.grants, bot.memories, "update", &mut lines);
    }
    if !u.switched_off.is_empty() {
        let names: Vec<String> = u.switched_off.iter().map(|a| one_line(a)).collect();
        let said = format!(
            "Routines it adds or changes, switched off on this Mac: {} (you switch each on)",
            names.join(", ")
        );
        lines.push(line(0, Whose::Forge, said));
    }
    if let Some(why) = &u.base_unread {
        let said = format!(
            "The template at {} can't be read ({}): a file you both changed is shown as yours \
             against the template's",
            short(&u.from),
            one_line(why)
        );
        lines.push(line(0, Whose::Forge, said));
    }
    if !u.files.is_empty() {
        lines.push(line(0, Whose::Forge, ""));
        let said = format!(
            "Files, {} changed (text from outside, not Pixelbots’)",
            u.files.len()
        );
        lines.push(line(0, Whose::Forge, said));
    }
    for f in &u.files {
        changed(f, &mut lines);
    }
    if !u.refused.is_empty() {
        lines.push(line(0, Whose::Forge, ""));
        lines.push(line(0, Whose::Forge, "It can't be applied as it is:"));
        for why in &u.refused {
            lines.push(line(2, Whose::Forge, one_line(why)));
        }
    }
    lines
}

/// A file one of you changed: what the update does with it, then how.
fn changed(f: &TemplateChange, lines: &mut Vec<Line>) {
    let path = one_line(&f.path);
    let what = match (f.by, f.taken, f.theirs.is_some()) {
        (ChangedBy::Yours, ..) => "only you changed it: yours stays",
        (ChangedBy::Theirs, _, true) => "the template changed it: its text is taken",
        (ChangedBy::Theirs, _, false) => "the template removed it: yours is removed",
        (ChangedBy::Both, false, _) => {
            "you both changed it: yours stays (`--take` it for the template's)"
        }
        (ChangedBy::Both, true, true) => {
            "you both changed it: the template's is taken, yours is lost"
        }
        (ChangedBy::Both, true, false) => {
            "you both changed it, and the template removed it: yours is removed"
        }
    };
    lines.push(line(0, Whose::Forge, format!("── {path}: {what}")));
    let (yours, theirs) = (f.yours.as_deref(), f.theirs.as_deref());
    match (f.by, &f.base) {
        (ChangedBy::Yours, _) => {}
        (ChangedBy::Both, Some(base)) => {
            lines.push(line(2, Whose::Forge, "yours (− at install, + yours):"));
            as_changed(base, yours.unwrap_or_default(), 2, lines);
            lines.push(line(
                2,
                Whose::Forge,
                "the template's (− at install, + the template's):",
            ));
            as_changed(base, theirs.unwrap_or_default(), 2, lines);
        }
        _ => as_changed(
            yours.unwrap_or_default(),
            theirs.unwrap_or_default(),
            2,
            lines,
        ),
    }
}

/// `new` against `old`, line by line, each after the gutter at `indent`;
/// both whole where they're too long to set side by side.
fn as_changed(old: &str, new: &str, indent: u16, lines: &mut Vec<Line>) {
    let (old, new) = (clean(old), clean(new));
    if let Some(diff) = diff(&old, &new) {
        for (mark, text) in diff {
            lines.push(line(indent, Whose::File, format!("{mark} {text}")));
        }
        return;
    }
    lines.extend(
        old.lines()
            .map(|l| line(indent, Whose::File, format!("− {l}"))),
    );
    lines.extend(
        new.lines()
            .map(|l| line(indent, Whose::File, format!("+ {l}"))),
    );
}

/// What installing did: the factory's files it wrote, by path.
pub fn installed(done: &TemplateInstalled) -> String {
    let off = if done.switched_off.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = done.switched_off.iter().map(|a| one_line(a)).collect();
        format!(
            " Its routines are off on this Mac until you switch them on: {}.",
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
