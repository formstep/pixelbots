//! Bounded journal replay for fresh Codex threads, not Claude's saved sessions.

use super::resume::resume_note;
use crate::runs::claude::Start;
use forge_core::conversation::{ChatMessage, Role};

// Bytes also bound characters, leaving ample room below Codex's 1,048,576-character cap.
const LIMIT: usize = 256 * 1024;
// Keep a useful working set intact even when older reads are very large.
const RECENT: usize = 8;
const OMITTED: &str = "Forge omitted older tool results to fit this session. They remain in the run's journal; read their sources again with Forge tools if needed.";
const TOO_LARGE: &str = "Codex's session context is too large even without older tool results; start a new run with a shorter task and a summary of this run";

pub(super) fn message(
    bot: &str,
    conversation: &[ChatMessage],
    start: &Start,
) -> Result<String, &'static str> {
    // Results are already in the replay. Repeating unseen_results here would
    // bypass its bound and duplicate potentially large results on resume.
    let note = match start {
        Start::New(_) => String::new(),
        Start::Resume(_) => resume_note(&[]),
    };
    bounded(bot, conversation, &note)
}

fn bounded(bot: &str, conversation: &[ChatMessage], note: &str) -> Result<String, &'static str> {
    let prefix = format!("{bot} (you, earlier): ");
    let visible = || {
        conversation
            .iter()
            .enumerate()
            .filter(|(_, m)| m.role != Role::System)
    };
    let count = visible().count() + usize::from(!note.is_empty());
    let mut size = visible()
        .map(|(_, m)| {
            m.content.len()
                + if m.role == Role::Assistant {
                    prefix.len()
                } else {
                    0
                }
        })
        .sum::<usize>()
        + note.len()
        + count.saturating_sub(1) * 2;
    let recent_from = conversation
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, m)| m.role == Role::Tool)
        .nth(RECENT - 1)
        .map_or(0, |(i, _)| i);
    let mut omitted_through = None;
    if size > LIMIT {
        // One notice replaces any number of old results; account for it before dropping any.
        size += OMITTED.len() + 2;
        for (i, m) in visible().filter(|(i, m)| *i < recent_from && m.role == Role::Tool) {
            size -= m.content.len() + 2;
            omitted_through = Some(i);
            if size <= LIMIT {
                break;
            }
        }
        if size > LIMIT {
            return Err(TOO_LARGE);
        }
    }
    let mut parts = Vec::new();
    if omitted_through.is_some() {
        parts.push(OMITTED.to_owned());
    }
    for (i, m) in visible() {
        if m.role == Role::Tool && omitted_through.is_some_and(|last| i <= last) {
            continue;
        }
        parts.push(match m.role {
            Role::Assistant => format!("{prefix}{}", m.content),
            _ => m.content.clone(),
        });
    }
    if !note.is_empty() {
        parts.push(note.to_owned());
    }
    Ok(parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_and_resumed_codex_threads_use_the_bound_without_repeating_results() {
        let mut conversation = vec![
            ChatMessage::user("task"),
            ChatMessage::tool_result("old", "discardable".repeat(LIMIT)),
        ];
        for n in 0..RECENT {
            conversation.push(ChatMessage::tool_result(
                n.to_string(),
                format!("result {n}"),
            ));
        }
        for start in [
            Start::New("fresh".into()),
            Start::Resume("claude-session".into()),
        ] {
            let text = message("dev", &conversation, &start).unwrap();
            assert!(text.len() <= LIMIT);
            for n in 0..RECENT {
                assert_eq!(text.matches(&format!("result {n}")).count(), 1);
            }
            assert_eq!(
                text.contains("Forge paused this session"),
                matches!(start, Start::Resume(_))
            );
        }
    }

    #[test]
    fn leaves_a_short_transcript_whole_and_excludes_system_instructions() {
        let conversation = [
            ChatMessage::system("system"),
            ChatMessage::user("task"),
            ChatMessage::assistant("answer"),
            ChatMessage::tool_result("c", "result"),
        ];
        assert_eq!(
            bounded("dev", &conversation, "resume").unwrap(),
            "task\n\ndev (you, earlier): answer\n\nresult\n\nresume"
        );
    }

    #[test]
    fn drops_oldest_results_first_without_changing_messages_or_the_journal() {
        let mut conversation = vec![
            ChatMessage::user("task: é🙂"),
            ChatMessage::tool_result("old", "old ".repeat(LIMIT)),
            ChatMessage::assistant("keep every word"),
            ChatMessage::tool_result("middle", "middle result"),
            ChatMessage::user("the person's correction"),
        ];
        for n in 0..RECENT {
            conversation.push(ChatMessage::tool_result(
                n.to_string(),
                format!("recent {n}"),
            ));
        }
        let before = conversation.clone();
        let result = bounded("dev", &conversation, "resume").unwrap();
        assert!(result.len() <= LIMIT);
        assert!(!result.contains("old old"));
        assert!(result.contains(OMITTED));
        assert!(result.contains("middle result"));
        assert!(result.contains("task: é🙂\n\ndev (you, earlier): keep every word\n\nmiddle result\n\nthe person's correction"));
        for n in 0..RECENT {
            assert!(result.contains(&format!("recent {n}")));
        }
        assert!(result.ends_with("resume"));
        assert_eq!(conversation, before);
    }

    #[test]
    fn omits_as_many_old_results_as_needed_but_never_the_newest_eight() {
        let mut conversation = vec![
            ChatMessage::tool_result("a", "oldest".repeat(LIMIT)),
            ChatMessage::tool_result("b", "second".repeat(LIMIT)),
        ];
        for n in 0..RECENT {
            conversation.push(ChatMessage::tool_result(n.to_string(), format!("keep {n}")));
        }
        let result = bounded("dev", &conversation, "").unwrap();
        assert_eq!(
            result,
            std::iter::once(OMITTED.to_owned())
                .chain((0..RECENT).map(|n| format!("keep {n}")))
                .collect::<Vec<_>>()
                .join("\n\n")
        );
    }

    #[test]
    fn refuses_when_the_omission_notice_would_exceed_the_limit() {
        let mut conversation = vec![
            ChatMessage::user("u".repeat(LIMIT - RECENT * 2)),
            ChatMessage::tool_result("old", "discardable"),
        ];
        for n in 0..RECENT {
            conversation.push(ChatMessage::tool_result(n.to_string(), ""));
        }
        assert_eq!(bounded("dev", &conversation, ""), Err(TOO_LARGE));
    }

    #[test]
    fn refuses_instead_of_cutting_required_messages_or_recent_results() {
        for required in [
            ChatMessage::user("u".repeat(LIMIT + 1)),
            ChatMessage::assistant("a".repeat(LIMIT)),
            ChatMessage::tool_result("new", "r".repeat(LIMIT + 1)),
        ] {
            let conversation = [ChatMessage::tool_result("old", "discardable"), required];
            assert_eq!(bounded("dev", &conversation, "resume"), Err(TOO_LARGE));
        }
    }

    #[test]
    fn counts_separators_resume_note_and_unicode_bytes_at_the_boundary() {
        let conversation = [ChatMessage::user("é".repeat(LIMIT / 2))];
        assert_eq!(bounded("dev", &conversation, "").unwrap().len(), LIMIT);
        assert_eq!(bounded("dev", &conversation, "r"), Err(TOO_LARGE));
    }
}
