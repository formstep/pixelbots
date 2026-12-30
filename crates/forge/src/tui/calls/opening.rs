//! Opening something in your Mac's text editor: forged says where the
//! folders are, and the rest is `opening`'s. Nothing waits for it.

use crate::tui::app::Msg;
use crate::tui::opening::mac::{self, Mac};
use crate::tui::opening::{Copied, Home, Opened, Opening, Source, copies};
use crate::tui::{Input, Session};
use anyhow::Context;
use forge::Client;
use forge_proto::{DaemonStatus, FactoryParams, ProjectInfo, method};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Open it, and tell the app what came of it.
pub async fn perform(opening: Opening, session: Arc<Session>, tx: mpsc::UnboundedSender<Input>) {
    let lit = opening.lit.clone();
    let answer = open(opening, &session, &Mac::this()).await;
    let answer = answer.map_err(|e| format!("{e:#}"));
    // The TUI may have quit meanwhile; then nobody needs the answer.
    let _ = tx.send(Input::App(Msg::Opened { lit, answer }));
}

async fn open(opening: Opening, session: &Session, mac: &Mac) -> anyhow::Result<Opened> {
    let name = opening.lit.name;
    let (file, opened) = match opening.from {
        Source::File { text } => {
            let copy = copy(mac, name, text).await?;
            (copy, Opened::Copy(Copied::ProjectFile))
        }
        Source::Document { home, path, text } => {
            if let Some(itself) = document(session, home, path).await? {
                (itself, Opened::Itself)
            } else {
                let text = text
                    .context("it isn't plain Markdown, and its text isn't on the page to copy")?;
                let copy = copy(mac, name, text).await?;
                (copy, Opened::Copy(Copied::NotMarkdown))
            }
        }
    };
    mac::as_text(mac, &file).await?;
    Ok(opened)
}

async fn copy(mac: &Mac, name: String, text: String) -> anyhow::Result<PathBuf> {
    let data = mac.data.clone();
    tokio::task::spawn_blocking(move || copies::make(&data, &name, &text)).await?
}

/// Where the document `path` is, if it's one that opens itself.
async fn document(session: &Session, home: Home, path: String) -> anyhow::Result<Option<PathBuf>> {
    let client = session.client();
    let client = client.context("Forge's background service isn't connected yet")?;
    let root = root(&client, session.factory(), home).await?;
    let found = tokio::task::spawn_blocking(move || {
        let at = mac::document(&root, &path)?;
        Ok(mac::reads_as_text(&at)?.then_some(at))
    });
    found.await?
}

/// Where `home` is on this Mac.
async fn root(client: &Client, factory: Option<String>, home: Home) -> anyhow::Result<PathBuf> {
    let path = match home {
        Home::Factory => {
            let status: DaemonStatus = client.call(method::DAEMON_STATUS, ()).await?;
            let mut all = status.factories.into_iter();
            let this = all.find(|f| Some(&f.id) == factory.as_ref());
            this.context("Forge doesn't have this factory any more")?
                .path
        }
        Home::MainProject => {
            let params = FactoryParams { factory };
            let all: Vec<ProjectInfo> = client.call(method::PROJECT_LIST, params).await?;
            let main = all.into_iter().find(|project| project.main);
            main.and_then(|main| main.path)
                .context("the main project has no folder on this Mac")?
        }
    };
    Ok(path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged::{self, FakeForged};
    use crate::tui::opening::mac::tests::{asked, stand_in};
    use crate::tui::opening::{Lit, Row};
    use crate::tui::projects::tests::shop;
    use serde_json::json;
    use std::path::Path;

    /// A copy needs no forged: its text is on the page already.
    #[tokio::test]
    async fn a_projects_file_opens_as_a_copy_with_the_text_of_its_page() {
        let dir = tempfile::tempdir().expect("a folder");
        let mac = stand_in(dir.path(), "");
        for name in ["page.html", "-aCalculator.md"] {
            let opening = Opening {
                lit: Lit {
                    row: Row::File(7),
                    name: name.into(),
                },
                from: Source::File {
                    text: "<script>go()</script>".into(),
                },
            };
            let opened = open(opening, &Session::default(), &mac).await;
            assert_eq!(opened.expect("opened"), Opened::Copy(Copied::ProjectFile));
            assert_eq!(copy_asked(dir.path(), name), "<script>go()</script>");
        }
    }

    /// The text of the copy of `name` that the stand-in in `dir` was asked
    /// to open as text.
    fn copy_asked(dir: &Path, name: &str) -> String {
        let asked = asked(dir);
        let [as_text, file] = &*asked else {
            panic!("{asked:?}");
        };
        assert_eq!(as_text, "-t");
        let called = format!("/{name}.txt");
        assert!(file.starts_with('/') && file.ends_with(&called), "{file}");
        std::fs::read_to_string(file).expect("the copy")
    }

    /// The document `path` of the factory, with `text` on its page.
    fn of_knowledge(path: &str, text: Option<&str>) -> Opening {
        Opening {
            lit: Lit {
                row: Row::Document(1),
                name: path.rsplit('/').next().unwrap_or(path).into(),
            },
            from: Source::Document {
                home: Home::Factory,
                path: path.into(),
                text: text.map(String::from),
            },
        }
    }

    #[tokio::test]
    async fn without_forged_a_document_isnt_opened() {
        let dir = tempfile::tempdir().expect("a folder");
        let mac = stand_in(dir.path(), "");
        let opening = of_knowledge("knowledge/GLOSSARY.md", Some("Words."));
        let refused = open(opening, &Session::default(), &mac).await;
        let why = refused.expect_err("no connection").to_string();
        assert_eq!(why, "Forge's background service isn't connected yet");
        assert!(!dir.path().join("asked").exists());
    }

    /// A forged with the factory `acme` at `factory`, and the main project
    /// at `main`.
    async fn forged(factory: &Path, main: Option<&str>) -> (Client, FakeForged) {
        let main = ProjectInfo {
            path: main.map(String::from),
            main: true,
            ..shop(&[])
        };
        let another = ProjectInfo {
            path: Some("/code/another".into()),
            main: false,
            ..shop(&[])
        };
        let acme = factory.display().to_string();
        fake_forged::start(move |call| {
            if call.method == method::PROJECT_LIST {
                return fake_forged::ok(call, [&another, &main]);
            }
            let factory = |id: &str, path: &str| {
                json!({ "id": id, "name": id, "path": path, "state": "ok", "bots": 4 })
            };
            let status = json!({ "version": "1", "protocol": 1, "pid": 1, "started_at_ms": 0,
                "data_dir": "/d", "socket": "/s", "active_runs": 0,
                "factories": [factory("other", "/factories/other"), factory("acme", &acme)] });
            fake_forged::ok(call, status)
        })
        .await
    }

    /// What comes of opening `opening` in `factory`, by the factory's id.
    async fn opened(opening: Opening, dir: &Path, factory: &str) -> Result<Opened, String> {
        let (client, _forged) = forged(&dir.join("acme"), None).await;
        let session = Session::default();
        *session.client.lock().expect("the lock") = Some(Arc::new(client));
        *session.factory.lock().expect("the lock") = Some(factory.into());
        let answer = open(opening, &session, &stand_in(dir, "")).await;
        answer.map_err(|e| e.to_string())
    }

    #[tokio::test]
    async fn a_document_of_plain_markdown_opens_itself() {
        let dir = tempfile::tempdir().expect("a folder");
        let there = dir.path().canonicalize().expect("its real path");
        let path = "knowledge/GLOSSARY.md";
        forge_testkit::write(&there, &format!("acme/{path}"), "# Words\n");
        // Its page may still load.
        let answer = opened(of_knowledge(path, None), &there, "acme").await;
        assert_eq!(answer, Ok(Opened::Itself));
        let itself = there.join("acme").join(path).display().to_string();
        assert_eq!(asked(&there), ["-t", &itself]);
    }

    /// A bot may have written it, and the Mac's editor draws a web page by
    /// its name or by how it begins.
    #[tokio::test]
    async fn any_other_document_opens_as_a_copy_of_its_page() {
        let dir = tempfile::tempdir().expect("a folder");
        for (name, holds) in [
            ("export.html", "# Words, and a token\n"),
            ("prices.HTML", "# Words, and a token\n"),
            ("export.rtf", "# Words, and a token\n"),
            ("export.svg", "# Words, and a token\n"),
            ("export", "# Words, and a token\n"),
            ("page.md", "\n<!DOCTYPE html><img src=\"//x.example/a\">"),
            ("rich.md", "{\\rtf1 a token}"),
        ] {
            let path = format!("knowledge/briefs/{name}");
            forge_testkit::write(dir.path(), &format!("acme/{path}"), holds);
            let opening = of_knowledge(&path, Some("Its text, [redacted]"));
            let answer = opened(opening, dir.path(), "acme").await;
            assert_eq!(answer, Ok(Opened::Copy(Copied::NotMarkdown)), "{name}");
            assert_eq!(copy_asked(dir.path(), name), "Its text, [redacted]");
        }
    }

    #[tokio::test]
    async fn a_document_that_cant_be_opened_never_reaches_your_editor() {
        let dir = tempfile::tempdir().expect("a folder");
        forge_testkit::write(dir.path(), "secret.md", "Not yours.");
        forge_testkit::write(dir.path(), "acme/knowledge/briefs/a.html", "<html>");
        let link = dir.path().join("acme/knowledge/link.md");
        std::os::unix::fs::symlink(dir.path().join("secret.md"), link).expect("a link");
        let link = "it isn't a plain file in its folder";
        let no_text = "it isn't plain Markdown, and its text isn't on the page to copy";
        let no_factory = "Forge doesn't have this factory any more";
        for (path, text, factory, why) in [
            ("knowledge/link.md", Some("x"), "acme", link),
            ("../secret.md", Some("x"), "acme", link),
            (
                "knowledge/gone.md",
                Some("x"),
                "acme",
                "it isn't there any more",
            ),
            ("knowledge/briefs/a.html", None, "acme", no_text),
            ("knowledge/briefs/a.html", Some("x"), "gone", no_factory),
        ] {
            let answer = opened(of_knowledge(path, text), dir.path(), factory).await;
            assert_eq!(answer, Err(why.into()), "{path}");
            assert!(!dir.path().join("asked").exists(), "{path}");
        }
    }

    #[tokio::test]
    async fn a_document_is_in_this_factory_or_in_the_main_project() {
        let found = async |home, main| {
            let (client, _forged) = forged(Path::new("/factories/acme"), main).await;
            let root = root(&client, Some("acme".into()), home).await;
            root.map_err(|e| e.to_string())
        };
        let factory = found(Home::Factory, None).await;
        assert_eq!(factory, Ok("/factories/acme".into()));
        let project = found(Home::MainProject, Some("/code/shop")).await;
        assert_eq!(project, Ok("/code/shop".into()));
        let unlinked = found(Home::MainProject, None).await;
        let why = "the main project has no folder on this Mac";
        assert_eq!(unlinked, Err(why.into()));
    }
}
