//! Answering an ask about an MCP server's tools (spec §11): yes OKs the
//! versions asked about, of the server as its entry was then, so bots are
//! offered them; no leaves them out, and the same set isn't asked about
//! again.

use super::super::Failure;
use super::{as_shown, info, name_shown, redactor_for};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice};
use crate::mcp::trust;
use forge_core::approval::{McpToolsAsk, Notice, Resolution, YesNo};
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{ApprovalInfo, code};
use forge_store::StoreError;
use forge_store::approvals::{self, Approval};
use forge_store::mcp as stored;
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &McpToolsAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    // Only for the server you were shown: an entry that changed since may
    // be another server.
    let server = if yes == YesNo::Yes {
        let loaded = host
            .loaded()
            .map_err(|why| Failure::new(code::CONFLICT, why))?;
        let now = loaded
            .factory
            .mcp
            .values()
            .find(|s| s.id.as_str() == ask.server)
            .filter(|s| trust::entry(s) == ask.entry);
        let Some(now) = now else {
            return Err(Failure::new(
                code::CONFLICT,
                format!(
                    "`{}`'s entry in mcp/servers.toml changed since you were asked; its tools \
                     are asked about again when they're next listed",
                    ask.server
                ),
            ));
        };
        Some(now.clone())
    } else {
        None
    };
    // OK'd by its entry alone: its tools are listed then, to be asked about.
    let listing = server.filter(|_| ask.server_only());
    let resolution = Resolution::yes_no(yes);
    let text = answered(ask, yes);
    let notice_id = daemon.ids.new_uuid().to_string();
    let asked_in = approval.channel.clone();
    let channel = asked_in.unwrap_or_else(|| host.main_chat());
    let (id, ask) = (approval.id, ask.clone());
    let answered = host
        .write(daemon.now_ms(), move |tx| {
            let answered = approvals::answer(tx, id, &resolution, "you")?;
            if yes == YesNo::Yes {
                let tools: Vec<(&str, &str)> = ask
                    .tools
                    .iter()
                    .map(|t| (t.name.as_str(), t.hash.as_str()))
                    .collect();
                stored::trust(tx, &ask.server, &ask.entry, &tools)?;
            }
            let about = Notice::Answers { id };
            post_approval_notice(tx, &notice_id, &channel, &text, None, "factory", &about)?;
            Ok::<_, StoreError>(answered)
        })
        .await?;
    if let Some(server) = listing {
        trust::list_okd(daemon, host, server);
    }
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}

/// The ask as clients see it, with the server's own words: what it says its
/// tools do.
pub(super) fn shown(m: &McpToolsAsk, secrets: &Redactor) -> forge_proto::McpToolsAsk {
    let line = |text: &str| as_shown(text, Lines::One, secrets);
    let lines = |texts: &[String]| texts.iter().map(|t| line(t)).collect();
    let named = |name: &str| name_shown(name, secrets);
    let prose = |text: &str| as_shown(text, Lines::Many, secrets);
    let tools = m.tools.iter().map(|t| forge_proto::McpToolAsked {
        name: named(&t.name),
        description: prose(&t.description),
        arguments: lines(&t.arguments),
        schema: prose(&t.schema),
        changed: t.changed,
    });
    forge_proto::McpToolsAsk {
        server: named(&m.server),
        reach: line(&m.reach),
        settings: lines(&m.settings),
        known: m.known,
        tools: tools.collect(),
    }
}

/// The notice that records your answer.
fn answered(ask: &McpToolsAsk, yes: YesNo) -> String {
    let (server, count) = (&ask.server, ask.tools.len());
    let tools = if count == 1 { "tool" } else { "tools" };
    match yes {
        YesNo::Yes if ask.server_only() => {
            format!("You OK'd `{server}`; Forge lists its tools now and asks you about them.")
        }
        YesNo::No if ask.server_only() => format!(
            "You turned down `{server}`; Forge doesn't start it for bots, and doesn't ask \
             again until its entry changes."
        ),
        YesNo::Yes => format!("You OK'd {count} {tools} of `{server}`; bots may be offered them."),
        YesNo::No => format!(
            "You turned down {count} {tools} of `{server}`; bots aren't offered them, and they \
             aren't asked about again until they change."
        ),
    }
}
