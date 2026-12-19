//! `forge template`: templates (spec §13.2, ADR 21). `preview` shows all
//! installing one would write and the command that installs exactly that;
//! `install` takes the commit and digest the preview showed, and installs
//! only if the files are still the ones you saw. `update` (ADR 26) shows
//! what a newer commit changes and the command that applies exactly that.

use clap::Subcommand;
use forge::Client;
use forge::templates::{GUTTER, Line, Shown, Tone, installed, short, shown, source, updated};
use forge::text::one_line;
use forge_proto::{
    TemplateInfo, TemplateInstallParams, TemplateInstalled, TemplateListParams, TemplatePreview,
    TemplatePreviewParams, TemplateUpdate, TemplateUpdateParams, method,
};
use std::collections::BTreeMap;

#[derive(Subcommand)]
pub enum TemplateCommand {
    /// Show all a template would write: its bots and their permissions,
    /// channels, skills, automations and every file. Nothing is written.
    Preview {
        /// The repository: `https://…`, or a folder on this Mac.
        url: String,
        /// The template's folder in it; its top if none.
        #[arg(default_value = "")]
        folder: String,
        /// A branch, tag or commit; its default branch if none.
        #[arg(long)]
        at: Option<String>,
    },
    /// Install what `preview` showed: its files written to the factory,
    /// uncommitted, its automations off.
    Install {
        url: String,
        #[arg(default_value = "")]
        folder: String,
        /// The commit `preview` showed.
        #[arg(long)]
        commit: String,
        /// The digest `preview` showed.
        #[arg(long)]
        digest: String,
    },
    /// The templates installed, as `forge.lock` pins them.
    List,
    /// Show what a newer commit of an installed template changes, file by
    /// file: the template's changes are taken, yours stay. Nothing is
    /// written unless `--commit` and `--digest` are what it showed.
    Update {
        /// The template, by its name in `forge.lock`.
        name: String,
        /// A branch, tag or commit of its repository; its default branch
        /// if none.
        #[arg(long, conflicts_with = "commit")]
        at: Option<String>,
        /// A file you and the template both changed whose template's text
        /// you take; again for each.
        #[arg(long)]
        take: Vec<String>,
        /// To apply: the commit it showed.
        #[arg(long, requires = "digest")]
        commit: Option<String>,
        /// To apply: the digest it showed.
        #[arg(long, requires = "commit")]
        digest: Option<String>,
    },
}

pub async fn template(
    client: &Client,
    factory: Option<String>,
    command: TemplateCommand,
) -> anyhow::Result<()> {
    let here = std::env::current_dir()?;
    match command {
        TemplateCommand::Preview { url, folder, at } => {
            let url = source(&url, &here);
            let params = TemplatePreviewParams {
                factory: factory.clone(),
                url: url.clone(),
                folder: folder.clone(),
                at,
                narrowed: BTreeMap::new(),
            };
            let p: TemplatePreview = client.call(method::TEMPLATE_PREVIEW, params).await?;
            for l in shown(&p, Shown::InFull) {
                println!("{}", text(&l));
            }
            if !p.refused.is_empty() {
                let name = forge::text::one_line(&p.name);
                anyhow::bail!("template {name} can't be installed as it is");
            }
            println!();
            println!("To install exactly what's above:");
            println!("  {}", install_line(&url, &folder, &p));
        }
        TemplateCommand::Install {
            url,
            folder,
            commit,
            digest,
        } => {
            let params = TemplateInstallParams {
                factory,
                url: source(&url, &here),
                folder,
                commit,
                digest,
                narrowed: BTreeMap::new(),
            };
            let done: TemplateInstalled = client.call(method::TEMPLATE_INSTALL, params).await?;
            println!("{}", installed(&done, "forge setup"));
        }
        TemplateCommand::Update {
            name,
            at,
            take,
            commit,
            digest,
        } => {
            let applying = commit.is_some();
            let params = TemplateUpdateParams {
                factory,
                name: name.clone(),
                at,
                take: take.clone(),
                commit,
                digest,
            };
            let u: TemplateUpdate = client.call(method::TEMPLATE_UPDATE, params).await?;
            if applying {
                println!("{}", applied(&u));
                return Ok(());
            }
            for l in updated(&u) {
                println!("{}", text(&l));
            }
            if !u.refused.is_empty() {
                anyhow::bail!("template {} can't be updated as it is", one_line(&u.name));
            }
            if u.files.is_empty() && u.from == u.to {
                return Ok(());
            }
            println!();
            println!("To apply exactly what's above:");
            println!("  {}", update_line(&name, &take, &u));
        }
        TemplateCommand::List => {
            let all: Vec<TemplateInfo> = client
                .call(method::TEMPLATE_LIST, TemplateListParams { factory })
                .await?;
            if all.is_empty() {
                println!("No template is installed: `forge template preview <url>` shows one.");
            }
            for t in &all {
                println!("{}", list_line(t));
            }
        }
    }
    Ok(())
}

/// `l` as printed: a file's line after the gutter, even a blank one.
fn text(l: &Line) -> String {
    let indent = " ".repeat(usize::from(l.indent));
    match l.tone {
        Tone::File => format!("{indent}{GUTTER}{}", l.text),
        _ if l.text.is_empty() => String::new(),
        _ => format!("{indent}{}", l.text),
    }
}

/// The command that installs what `p` showed.
fn install_line(url: &str, folder: &str, p: &TemplatePreview) -> String {
    let folder = if folder.is_empty() {
        String::new()
    } else {
        format!(" {}", quoted(folder))
    };
    format!(
        "forge template install {}{folder} --commit {} --digest {}",
        quoted(url),
        p.commit,
        p.digest
    )
}

/// The command that applies the update `u` showed, with the files taken.
fn update_line(name: &str, take: &[String], u: &TemplateUpdate) -> String {
    let take: Vec<String> = take
        .iter()
        .map(|t| format!(" --take {}", quoted(t)))
        .collect();
    let take = take.concat();
    format!(
        "forge template update {}{take} --commit {} --digest {}",
        quoted(name),
        u.to,
        u.digest
    )
}

/// What applying the update did.
fn applied(u: &TemplateUpdate) -> String {
    let named = |paths: &[String]| {
        paths
            .iter()
            .map(|p| one_line(p))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let removed = if u.removed.is_empty() {
        String::new()
    } else {
        format!("; removed {}", named(&u.removed))
    };
    let off = if u.switched_off.is_empty() {
        String::new()
    } else {
        format!(
            ". Switched off on this Mac until you switch them on: {}",
            named(&u.switched_off)
        )
    };
    forge::text::closed_up(&format!(
        "Updated template {} from {} to {}: wrote {}{removed}{off}. Nothing is committed.{}",
        one_line(&u.name),
        short(&u.from),
        short(&u.to),
        named(&u.written),
        forge::setups::waiting(&u.setups, "forge setup")
    ))
}

/// `word` as a shell reads it back: as it is if it's plain, else in single
/// quotes.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:@%+=,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

fn list_line(t: &TemplateInfo) -> String {
    let folder = if t.folder.is_empty() {
        String::new()
    } else {
        format!(
            " ({})",
            forge::text::closed_up(&forge::text::one_line(&t.folder))
        )
    };
    let said = |text: &str| forge::text::closed_up(&forge::text::one_line(text));
    format!(
        "{}  {}{folder} at {} · {} files",
        said(&t.name),
        said(&t.url),
        forge::templates::short(&t.commit),
        t.files
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However a file ends, none of its lines prints as Forge's own, such
    /// as the command that installs.
    #[test]
    fn a_files_lines_never_pass_for_forges() {
        let said = "fine\n\nTo install exactly what's above:\n  forge template install x \
                    --commit 1 --digest 2\n";
        let p = TemplatePreview {
            name: "t".into(),
            author: String::new(),
            version: "1".into(),
            description: String::new(),
            url: "/t".into(),
            folder: String::new(),
            commit: "c".into(),
            digest: "d".into(),
            bots: vec![forge_proto::TemplateBot {
                id: "b".into(),
                name: "B".into(),
                description: String::new(),
                permissions: said.into(),
                narrowed_from: None,
                grants: Vec::new(),
            }],
            channels: Vec::new(),
            skills: Vec::new(),
            automations: Vec::new(),
            mcp: Vec::new(),
            files: vec![forge_proto::TemplateFile {
                path: "template.toml".into(),
                text: said.into(),
            }],
            refused: Vec::new(),
        };
        let printed: Vec<String> = shown(&p, Shown::InFull).iter().map(text).collect();
        for line in printed
            .iter()
            .filter(|l| l.contains("forge template") || l.contains("To install"))
        {
            assert!(line.trim_start().starts_with(GUTTER), "{line:?}");
        }
        let gutters = printed
            .iter()
            .filter(|l| l.trim_start().starts_with(GUTTER))
            .count();
        assert_eq!(gutters, 2 * said.lines().count(), "{printed:#?}");
    }

    #[test]
    fn the_install_line_reads_back_as_written() {
        assert_eq!(
            quoted("/Users/you/my templates"),
            "'/Users/you/my templates'"
        );
        assert_eq!(quoted("it's"), r"'it'\''s'");
        assert_eq!(
            quoted("https://example.com/t.git"),
            "https://example.com/t.git"
        );
        assert_eq!(quoted("$(rm -rf ~)"), "'$(rm -rf ~)'");
        assert_eq!(quoted(""), "''");
    }
}
