//! A Done yes uses the same signed boundary, including all its warnings.
use super::*;

fn done() -> ApprovalInfo {
    serde_json::from_str(include_str!(
        "../../../../../forge-proto/tests/phone/v1/ask/done.json"
    ))
    .unwrap()
}

#[test]
fn a_done_yes_is_signed_and_a_no_is_said_in_the_cards_chat() {
    assert_eq!(
        may_give(ApprovalKind::Done, &answer(GrantScope::Once)).unwrap(),
        (Row::Signed, Answer::Once)
    );
    assert_eq!(
        refusal(may_give(ApprovalKind::Done, &answer(GrantScope::Deny))),
        no("say what's missing in the card's chat")
    );
    let with_words = ApprovalResolveParams {
        words: Some("ship it".into()),
        ..answer(GrantScope::Once)
    };
    assert_eq!(
        refusal(may_give(ApprovalKind::Done, &with_words)),
        no("a phone's answer takes no words; say why on the Mac")
    );
}

#[test]
fn done_needs_the_switch_a_paired_answer_key_and_a_signature() {
    let its = Its::new();
    let asked = done();
    for (signer, signed, why) in [
        (
            Signer {
                is_taken: false,
                ..its.signer()
            },
            Some(signed(&its.key, &its.over(&asked))),
            "this Mac takes that answer on the Mac only",
        ),
        (
            Signer {
                key: None,
                ..its.signer()
            },
            Some(signed(&its.key, &its.over(&asked))),
            "this phone has no answer key; answer on the Mac",
        ),
        (its.signer(), None, "this answer needs Face ID on the phone"),
    ] {
        assert_eq!(refusal(to_hold(signer, (3, Answer::Once), signed)), no(why));
    }
    assert!(
        holds(its.signer(), signed(&its.key, &its.over(&asked)), &asked)
            .unwrap()
            .signed
            .is_some()
    );
}

#[test]
fn a_done_yes_cannot_be_moved_to_another_ask_factory_or_older_warning() {
    let its = Its::new();
    let asked = done();
    let mut changed = Vec::new();
    let mut other = asked.clone();
    other.id += 1;
    changed.push(other);
    for field in 0..3 {
        let mut now = asked.clone();
        let Ask::Done(done) = &mut now.ask else {
            unreachable!()
        };
        match field {
            0 => done.tainted = !done.tainted,
            1 => done.missed = None,
            _ => {
                done.branch
                    .as_mut()
                    .unwrap()
                    .comes_in
                    .as_mut()
                    .unwrap()
                    .ahead += 1;
            }
        }
        changed.push(now);
    }
    for now in changed {
        assert_eq!(
            refusal(holds(
                its.signer(),
                signed(&its.key, &its.over(&asked)),
                &now
            )),
            (code::CONFLICT, CHANGED.into())
        );
    }
    let mut request = signed(
        &its.key,
        &Over {
            factory: "other",
            ..its.over(&asked)
        },
    );
    request.signed.shown = shown("acme", &asked).unwrap().to_string();
    assert_eq!(refusal(holds(its.signer(), request, &asked)), no(NO_MATCH));
}

#[test]
fn a_done_branch_without_its_arrival_description_cannot_be_signed() {
    let mut asked = done();
    let Ask::Done(done) = &mut asked.ask else {
        unreachable!()
    };
    done.branch.as_mut().unwrap().comes_in = None;
    assert_eq!(shown("acme", &asked), None);
}
