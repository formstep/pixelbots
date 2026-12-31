//! What a phone may answer (docs/spec-relay.md §6.1): a mention, seen or
//! dismissed. Every other ask is answered on the Mac.
//!
//! `rpc::approvals` asks this for a phone's answer before it looks at
//! anything else of it, so what the Mac's clients are allowed widens nothing
//! here.

use forge_core::approval::ApprovalKind;
use forge_proto::{ApprovalResolveParams, GrantScope, RpcError, code};

/// Whether a phone may give the answer `p` to an ask of this `kind`.
pub(crate) fn check(kind: ApprovalKind, p: &ApprovalResolveParams) -> Result<(), RpcError> {
    let refused = |why| Err(RpcError::new(code::FORBIDDEN, why));
    match p.answer {
        GrantScope::Once | GrantScope::Deny => {}
        GrantScope::Run | GrantScope::Mac | GrantScope::Team => {
            return refused("a phone answers once or deny; keep a rule on the Mac");
        }
    }
    if p.command.is_some() {
        return refused("a phone can't edit a command");
    }
    // By its name alone: a kind that's added is refused before anyone
    // thinks of it.
    if kind != ApprovalKind::Mention {
        return refused("answer this on the Mac");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWERS: [GrantScope; 5] = [
        GrantScope::Once,
        GrantScope::Run,
        GrantScope::Mac,
        GrantScope::Team,
        GrantScope::Deny,
    ];

    fn answer(answer: GrantScope, command: Option<&str>) -> ApprovalResolveParams {
        ApprovalResolveParams {
            factory: None,
            id: 1,
            answer,
            command: command.map(Into::into),
            words: None,
        }
    }

    #[test]
    fn a_phone_answers_a_mention_once_or_deny_and_nothing_else() {
        let mut taken = Vec::new();
        for &kind in ApprovalKind::ALL {
            for scope in ANSWERS {
                let said = check(kind, &answer(scope, None));
                let keeps_a_rule = !matches!(scope, GrantScope::Once | GrantScope::Deny);
                let why = if keeps_a_rule {
                    "a phone answers once or deny; keep a rule on the Mac"
                } else {
                    "answer this on the Mac"
                };
                match said {
                    Ok(()) => taken.push((kind, scope)),
                    Err(e) => {
                        assert_eq!(e.code, code::FORBIDDEN, "{kind} {scope:?}");
                        assert_eq!(e.message, why, "{kind} {scope:?}");
                    }
                }
            }
        }
        let mention = ApprovalKind::Mention;
        assert_eq!(
            taken,
            [(mention, GrantScope::Once), (mention, GrantScope::Deny)]
        );
        assert!(ApprovalKind::ALL.len() > 15, "the walk is over all of them");
    }

    #[test]
    fn a_phone_edits_no_command_whatever_is_asked() {
        for &kind in ApprovalKind::ALL {
            for command in ["ls", ""] {
                let refused = check(kind, &answer(GrantScope::Once, Some(command)));
                let why = refused.expect_err("refused");
                assert_eq!(why.code, code::FORBIDDEN, "{kind}");
                assert_eq!(why.message, "a phone can't edit a command", "{kind}");
            }
        }
    }
}
