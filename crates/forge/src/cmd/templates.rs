//! `forge template`: templates (spec §13.2, ADR 21). `preview` shows all
//! installing one would write and the command that installs exactly that;
//! `install` takes the commit and digest the preview showed, and installs
//! only if the files are still the ones you saw.

use clap::Subcommand;
use forge::Client;
use forge::templates::{Line, installed, shown, source};
use forge_proto::{
    TemplateInfo, TemplateInstallParams, TemplateInstalled, TemplateListParams, TemplatePreview,
    TemplatePreviewParams, method,
};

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
            };
            let p: TemplatePreview = client.call(method::TEMPLATE_PREVIEW, params).await?;
            for l in shown(&p) {
                println!("{}", text(&l));
            }
            if !p.refused.is_empty() {
                anyhow::bail!("template {} can't be installed as it is", p.name);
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
            };
            let done: TemplateInstalled = client.call(method::TEMPLATE_INSTALL, params).await?;
            println!("{}", installed(&done));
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

fn text(l: &Line) -> String {
    if l.text.is_empty() {
        return String::new();
    }
    format!("{}{}", " ".repeat(usize::from(l.indent)), l.text)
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
        format!(" ({})", forge::text::one_line(&t.folder))
    };
    format!(
        "{}  {}{folder} at {} · {} files",
        forge::text::one_line(&t.name),
        forge::text::one_line(&t.url),
        forge::templates::short(&t.commit),
        t.files
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
