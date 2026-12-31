//! Each check alone; `tests/scenarios/phone_answers.rs` has them through a
//! relay, and a run that goes on by what was answered.

use super::*;
use forge_core::digest::sha256_hex;
use forge_phone::keys::{MacKey, Signs as _};
use forge_proto::{
    AskedWrite, Budget, BudgetAsk, EditAsk, FileOp, GateAsk, Keep, MentionAsk, PermissionAsk,
};

mod done;

const ANSWERS: [GrantScope; 5] = [
    GrantScope::Once,
    GrantScope::Run,
    GrantScope::Mac,
    GrantScope::Team,
    GrantScope::Deny,
];
const SIGNED: [ApprovalKind; 4] = [
    ApprovalKind::Permission,
    ApprovalKind::Budget,
    ApprovalKind::RunStart,
    ApprovalKind::Gate,
];
const REQUEST: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77";
const OTHER_REQUEST: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e78";
const NO_MATCH: &str = "the answer's signature doesn't match";
const CHANGED: &str = "the ask changed since it was shown; look again";
const NOT_WHOLE: &str = "a phone isn't shown all of this ask; answer it on the Mac";

fn answer(answer: GrantScope) -> ApprovalResolveParams {
    ApprovalResolveParams {
        factory: None,
        id: 812,
        answer,
        command: None,
        words: None,
    }
}

fn refusal<T: std::fmt::Debug>(said: Result<T, RpcError>) -> (i64, String) {
    let refused = said.expect_err("refused");
    (refused.code, refused.message)
}

fn no(why: &str) -> (i64, String) {
    (code::FORBIDDEN, why.to_string())
}

// ------------------------------------------------- 1: what may be answered

#[test]
fn a_phone_answers_once_or_deny_and_only_the_kinds_that_are_its() {
    let mut taken = Vec::new();
    for &kind in ApprovalKind::ALL {
        for scope in ANSWERS {
            let said = may_give(kind, &answer(scope));
            let keeps_a_rule = !matches!(scope, GrantScope::Once | GrantScope::Deny);
            let why = if keeps_a_rule {
                "a phone answers once or deny; keep a rule on the Mac"
            } else if kind == ApprovalKind::Done && scope == GrantScope::Deny {
                "say what's missing in the card's chat"
            } else {
                "answer this on the Mac"
            };
            match said {
                Ok((row, _)) => taken.push((kind, scope, row)),
                Err(e) => assert_eq!(refusal::<()>(Err(e)), no(why), "{kind} {scope:?}"),
            }
        }
    }
    // A question only gets as far as `approval.resolve`'s own refusal.
    let unsigned = [ApprovalKind::Mention, ApprovalKind::Question];
    let unsigned = unsigned.map(|kind| (kind, Row::Unsigned));
    let signed = SIGNED.map(|kind| (kind, Row::Signed));
    let its = unsigned.into_iter().chain(signed);
    let its = its.flat_map(|(kind, row)| {
        [GrantScope::Once, GrantScope::Deny].map(|scope| (kind, scope, row))
    });
    let its: Vec<_> = its
        .chain([(ApprovalKind::Done, GrantScope::Once, Row::Signed)])
        .collect();
    assert_eq!(taken.len(), its.len(), "{taken:?}");
    for one in its {
        assert!(taken.contains(&one), "{one:?}");
    }
    assert!(ApprovalKind::ALL.len() > 15, "the walk is over all of them");
}

#[test]
fn a_phone_edits_no_command_whatever_is_asked() {
    for &kind in ApprovalKind::ALL {
        for command in ["ls", ""] {
            let edited = ApprovalResolveParams {
                command: Some(command.into()),
                ..answer(GrantScope::Once)
            };
            let said = refusal(may_give(kind, &edited));
            assert_eq!(said, no("a phone can't edit a command"), "{kind}");
        }
    }
}

/// What isn't signed isn't told a bot as if it was.
#[test]
fn a_signed_answer_takes_no_words() {
    for kind in SIGNED {
        for scope in [GrantScope::Once, GrantScope::Deny] {
            let with_words = ApprovalResolveParams {
                words: Some("use edit_file".into()),
                ..answer(scope)
            };
            let why = "a phone's answer takes no words; say why on the Mac";
            assert_eq!(refusal(may_give(kind, &with_words)), no(why), "{kind}");
        }
    }
}

// ------------------------------------------------------- the phone's side

/// A phone's answer key and the key of the Mac it's paired with.
struct Its {
    key: MacKey,
    mac: MacKey,
}

/// What an answer is signed over, all of which the test may choose.
struct Over<'a> {
    mac: &'a MacKey,
    factory: &'a str,
    asked: &'a ApprovalInfo,
    answer: Answer,
    request: &'a str,
}

impl Its {
    fn new() -> Self {
        let key = || MacKey::generate().expect("a key");
        Self {
            key: key(),
            mac: key(),
        }
    }

    fn signer(&self) -> Signer {
        Signer {
            is_taken: true,
            key: Some(self.key.public_key()),
            mac: Some(self.mac.public_key().hash()),
        }
    }

    /// What it signs when everything is as it should be.
    fn over<'a>(&'a self, asked: &'a ApprovalInfo) -> Over<'a> {
        Over {
            mac: &self.mac,
            factory: "acme",
            asked,
            answer: Answer::Once,
            request: REQUEST,
        }
    }
}

/// `over` signed with `key`, as it comes in the request [`REQUEST`]; its
/// `shown` is what the phone was sent of its ask.
fn signed(key: &MacKey, over: &Over<'_>) -> SignedRequest {
    let shown = shown(over.factory, over.asked).expect("it's to be signed");
    let answered = Answered {
        mac: &over.mac.public_key().hash(),
        factory: over.factory,
        approval: over.asked.id,
        answer: over.answer,
        shown: &shown,
        request: RequestId::parse(over.request).expect("a UUID"),
    };
    let message = answered.message().expect("a short id");
    let signature = key.sign(&message).expect("it signs");
    SignedRequest {
        signed: SignedAnswer {
            shown: shown.to_string(),
            signature: STANDARD.encode(signature),
        },
        request_id: REQUEST.into(),
    }
}

/// What forged says to a `once` of phone 3 for `asked`, signed so.
fn holds(signer: Signer, request: SignedRequest, asked: &ApprovalInfo) -> Result<Via, RpcError> {
    to_hold(signer, (3, Answer::Once), Some(request))?.holds("acme", asked)
}

fn asked(ask: Ask) -> ApprovalInfo {
    ApprovalInfo {
        id: 812,
        status: ApprovalStatus::Pending,
        run: Some(152),
        requested_by: "developer".into(),
        channel: Some("#80".into()),
        ask,
        answer: None,
        said: None,
        created_at_ms: 1,
    }
}

fn permission(target: AskTarget) -> ApprovalInfo {
    asked(Ask::Permission(PermissionAsk {
        tool: "a_tool".into(),
        target,
        reason: None,
        keep: Keep::Rules(Vec::new()),
    }))
}

fn command(line: &str) -> ApprovalInfo {
    permission(AskTarget::Command {
        line: line.into(),
        asking: vec![line.into()],
        cwd: "/p".into(),
        given: Vec::new(),
    })
}

fn write(more: u32) -> AskedWrite {
    AskedWrite {
        new: true,
        empty: false,
        added: 1,
        removed: 0,
        diff: Vec::new(),
        more,
    }
}

fn file(op: FileOp, write: Option<AskedWrite>) -> ApprovalInfo {
    permission(AskTarget::File {
        op,
        path: "a.rs".into(),
        write,
    })
}

fn edit(description: Option<AskedWrite>) -> ApprovalInfo {
    permission(AskTarget::Edit(Box::new(EditAsk {
        card: 80,
        project: "shop".into(),
        title: "Export".into(),
        new_title: None,
        description,
        labels: None,
        priority: None,
        assignee: None,
    })))
}

#[test]
fn an_answer_signed_for_what_was_shown_holds_and_is_kept_with_what_it_signed() {
    let its = Its::new();
    let asks = [
        command("npm test"),
        file(FileOp::Write, Some(write(0))),
        file(FileOp::Delete, None),
        edit(Some(write(0))),
        edit(None),
        asked(Ask::Budget(BudgetAsk {
            budget: Budget::Tokens,
            reached: "its token budget".into(),
            more: "as many more".into(),
        })),
        asked(Ask::Gate(GateAsk {
            workflow: "feature".into(),
            run: 1,
            step: "approve".into(),
            attempt: 1,
            card: None,
            commit: None,
        })),
    ];
    for asked in asks {
        let request = signed(&its.key, &its.over(&asked));
        let (shown, signature) = (
            request.signed.shown.clone(),
            request.signed.signature.clone(),
        );
        let via = holds(its.signer(), request, &asked).expect("it holds");
        let kept = Via {
            phone: 3,
            signed: Some(Signed { shown, signature }),
        };
        assert_eq!(via, kept);
    }
}

/// The last of the first check, and the second.
#[test]
fn a_mac_that_takes_none_a_phone_without_a_key_and_an_answer_without_a_signature_are_refused() {
    let its = Its::new();
    let asked = command("npm test");
    let request = || Some(signed(&its.key, &its.over(&asked)));
    let off = Signer {
        is_taken: false,
        ..its.signer()
    };
    let keyless = Signer {
        key: None,
        ..its.signer()
    };
    let switched_off = "this Mac takes that answer on the Mac only";
    let no_key = "this phone has no answer key; answer on the Mac";
    let face_id = "this answer needs Face ID on the phone";
    for (signer, request, why) in [
        (off, request(), switched_off),
        (off, None, switched_off),
        (keyless, request(), no_key),
        (keyless, None, no_key),
        (its.signer(), None, face_id),
    ] {
        let said = to_hold(signer, (3, Answer::Once), request);
        assert_eq!(refusal(said), no(why));
    }
}

// -------------------------------------------------------- 3: all is shown

/// A yes would cover what the phone wasn't sent.
#[test]
fn an_ask_thats_cut_has_no_hash_and_takes_no_answer() {
    let its = Its::new();
    for cut in [
        file(FileOp::Write, Some(write(1))),
        file(FileOp::Write, None),
        edit(Some(write(1))),
    ] {
        assert_eq!(shown("acme", &cut), None, "{cut:?}");
        // Signed for the ask as if all of it was there.
        let request = signed(&its.key, &its.over(&command("npm test")));
        let said = holds(its.signer(), request, &cut);
        assert_eq!(refusal(said), no(NOT_WHOLE), "{cut:?}");
    }
}

/// forged cuts none of these, however long.
#[test]
fn a_long_card_or_comment_is_sent_whole_and_has_a_hash() {
    let long = "x".repeat(100_000);
    let card = permission(AskTarget::Card {
        project: "shop".into(),
        title: "Export".into(),
        description: long.clone(),
        labels: Vec::new(),
        priority: None,
        ready: None,
    });
    let comment = permission(AskTarget::Comment {
        card: 80,
        text: long,
    });
    for asked in [card, comment] {
        assert!(shown("acme", &asked).is_some());
    }
}

#[test]
fn only_an_ask_that_waits_and_is_answered_signed_has_a_hash() {
    let waits = command("npm test");
    assert!(shown("acme", &waits).is_some());
    for status in [
        ApprovalStatus::Approved,
        ApprovalStatus::Rejected,
        ApprovalStatus::Expired,
        ApprovalStatus::Superseded,
    ] {
        let over = ApprovalInfo {
            status,
            ..waits.clone()
        };
        assert_eq!(shown("acme", &over), None, "{status:?}");
    }
    let mention = asked(Ask::Mention(MentionAsk {
        bot: "developer".into(),
        channel: "all".into(),
        message: None,
        run: 152,
        text: "@you look".into(),
        tainted: false,
    }));
    assert_eq!(shown("acme", &mention), None);
}

/// The bytes as the spec has them, written out: a phone never makes them,
/// so nothing else would notice another order or name.
#[test]
fn the_hash_is_over_the_ask_as_its_sent() {
    let ask = asked(Ask::Budget(BudgetAsk {
        budget: Budget::Tokens,
        reached: "its budget".into(),
        more: "more".into(),
    }));
    let json = r##"{"factory":"acme","id":812,"run":152,"requested_by":"developer","channel":"#80","ask":{"kind":"budget","budget":"tokens","reached":"its budget","more":"more"}}"##;
    let hash = sha256_hex(format!("forge-phone ask v1\0{json}").as_bytes());
    let said = shown("acme", &ask).expect("a hash").to_string();
    assert_eq!(said, hash);
}

// ------------------------------------------------- 4: it's what was shown

#[test]
fn an_ask_that_changed_since_it_was_shown_is_looked_at_again() {
    let its = Its::new();
    let was = command("npm test");
    let conflict = (code::CONFLICT, CHANGED.to_string());
    let bot = ApprovalInfo {
        requested_by: "qa".into(),
        ..was.clone()
    };
    let run = ApprovalInfo {
        run: None,
        ..was.clone()
    };
    let place = ApprovalInfo {
        channel: None,
        ..was.clone()
    };
    for now in [command("npm test -- --all"), bot, run, place] {
        let request = signed(&its.key, &its.over(&was));
        let said = holds(its.signer(), request, &now);
        assert_eq!(refusal(said), conflict, "{now:?}");
    }
    // Nor is another way to write it the same.
    let good = signed(&its.key, &its.over(&was)).signed.shown;
    for shown in [
        String::new(),
        good.to_uppercase() + "\n",
        good[1..].to_string(),
        format!(" {good}"),
    ] {
        let mut request = signed(&its.key, &its.over(&was));
        request.signed.shown = shown;
        let said = holds(its.signer(), request, &was);
        assert_eq!(refusal(said), conflict);
    }
}

// --------------------------------------------------- 5: it's what's signed

/// Each part of what's signed, in turn another than what's answered. An
/// ask's id and its factory are in its hash too, so the hash that's sent is
/// the right one here, and only the signature is over another.
#[test]
fn a_signature_over_anything_else_doesnt_hold() {
    let its = Its::new();
    let asked = command("npm test");
    let other_ask = ApprovalInfo {
        id: 813,
        ..asked.clone()
    };
    let changed = command("npm run release");
    let other_mac = MacKey::generate().expect("a key");
    let right = || its.over(&asked);
    let others = [
        (
            "ask",
            Over {
                asked: &other_ask,
                ..right()
            },
        ),
        (
            "text",
            Over {
                asked: &changed,
                ..right()
            },
        ),
        (
            "factory",
            Over {
                factory: "shop",
                ..right()
            },
        ),
        (
            "Mac",
            Over {
                mac: &other_mac,
                ..right()
            },
        ),
        (
            "answer",
            Over {
                answer: Answer::Deny,
                ..right()
            },
        ),
        (
            "request",
            Over {
                request: OTHER_REQUEST,
                ..right()
            },
        ),
    ];
    let shown = signed(&its.key, &right()).signed.shown;
    for (what, over) in others {
        let mut request = signed(&its.key, &over);
        request.signed.shown.clone_from(&shown);
        let said = holds(its.signer(), request, &asked);
        assert_eq!(refusal(said), no(NO_MATCH), "another {what}");
    }
}

#[test]
fn a_signature_of_another_key_or_none_at_all_doesnt_hold() {
    let its = Its::new();
    let asked = command("npm test");
    let other = MacKey::generate().expect("a key");
    let said = holds(its.signer(), signed(&other, &its.over(&asked)), &asked);
    assert_eq!(refusal(said), no(NO_MATCH), "another phone's");

    let good = signed(&its.key, &its.over(&asked)).signed.signature;
    for signature in [
        String::new(),
        "!".into(),
        STANDARD.encode("no signature"),
        good[..good.len() - 4].to_string(),
        format!("{good}\n"),
    ] {
        let mut request = signed(&its.key, &its.over(&asked));
        request.signed.signature.clone_from(&signature);
        let said = holds(its.signer(), request, &asked);
        assert_eq!(refusal(said), no(NO_MATCH), "{signature:?}");
    }
}

/// It can't be while the phone is connected, and it's no yes.
#[test]
fn without_the_macs_key_nothing_holds() {
    let its = Its::new();
    let asked = command("npm test");
    let signer = Signer {
        mac: None,
        ..its.signer()
    };
    let said = holds(signer, signed(&its.key, &its.over(&asked)), &asked);
    let why = "this Mac's keys aren't at hand; try again".to_string();
    assert_eq!(refusal(said), (code::CONFLICT, why));
}
