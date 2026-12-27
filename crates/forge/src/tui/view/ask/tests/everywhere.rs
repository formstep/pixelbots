//! One ask is the same on Waiting and on its card: the same keys give the
//! same answers there, and answered in one it's answered in both.

use super::fit::asks::long_asks;
use super::*;
use crate::tui::app::Effect;
use crate::tui::app::Request;
use crate::tui::card_page::tests::at_work;
use crate::tui::keys::asks::tests::settle;
use forge_proto::GrantScope;

/// `asked` on card 83, with the card's page open and settled there.
fn on_its_card(asked: &ApprovalInfo) -> App {
    let mut app = at_work();
    app.update(Msg::Resized {
        width: 164,
        height: 60,
    });
    let mut asked = asked.clone();
    asked.channel = Some("#83".into());
    match &mut asked.ask {
        Ask::Done(done) => done.card = 83,
        Ask::Mention(mention) => mention.channel = "#83".into(),
        _ => {}
    }
    show(&mut app, vec![asked]);
    app
}

/// The same, seen on Waiting.
fn on_waiting(asked: &ApprovalInfo) -> App {
    let mut app = on_its_card(asked);
    app.open_waiting();
    settle(&mut app);
    app
}

/// Every kind and target that's answered yes or no, by name. A question isn't:
/// its keys are the same everywhere in `saying_no`'s tests.
fn every_kind() -> Vec<(&'static str, ApprovalInfo)> {
    let mention = crate::tui::keys::asks::tests::mention_ask(9);
    let gate = ApprovalInfo {
        ask: Ask::Gate(forge_proto::GateAsk {
            workflow: "feature".into(),
            run: 3,
            step: "approve".into(),
            attempt: 1,
            card: Some(83),
            commit: None,
        }),
        ..mention.clone()
    };
    let mut asks = long_asks();
    asks.retain(|(_, asked)| !matches!(asked.ask, Ask::Question(_)));
    asks.extend([("mention", mention), ("gate", gate)]);
    asks
}

/// The answer `effects` give forged, if they do.
fn answer(effects: &[Effect]) -> Option<GrantScope> {
    effects.iter().find_map(|effect| match effect {
        Effect::Request(Request::Resolve { id: 9, answer, .. }) => Some(*answer),
        _ => None,
    })
}

#[test]
fn every_kind_is_answered_alike_on_waiting_and_on_its_card() {
    for (kind, asked) in every_kind() {
        let mut given = Vec::new();
        for key in ['y', 'n', 'e', '1', '2', '3', '4'] {
            let [there, here] = [on_its_card(&asked), on_waiting(&asked)].map(|mut app| {
                let effects = press(&mut app, KeyCode::Char(key));
                let after = press(&mut app, KeyCode::Char('y'));
                let first = answer(&effects);
                if first.is_some() {
                    assert_eq!(answer(&after), None, "{kind}, {key}: answered once");
                }
                let edits = effects.iter().any(|e| matches!(e, Effect::Edit(_)));
                (first, edits, app.composer.text().to_owned())
            });
            assert_eq!(there, here, "{kind}, {key}");
            given.extend(here.0);
        }
        assert!(given.contains(&GrantScope::Once), "{kind}: {given:?}");
        // `n` answers at once, except where it takes your words first.
        let refuses = given.contains(&GrantScope::Deny);
        let takes_words = matches!(asked.ask, Ask::Permission(_) | Ask::Done(_));
        assert_eq!(refuses, !takes_words, "{kind}: {given:?}");
    }
}

/// Answered on one of the two, the other takes no key for it: not while
/// forged's reply is on its way, and not once the ask is gone. Refused, it's
/// open on both again.
#[test]
fn an_ask_answered_in_one_place_is_answered_in_both() {
    let open_card = |app: &mut App| {
        app.open_card(83);
        settle(app);
    };
    let open_waiting = |app: &mut App| {
        app.open_waiting();
        settle(app);
    };
    for (kind, asked) in every_kind() {
        for waiting_first in [true, false] {
            let mut app = if waiting_first {
                on_waiting(&asked)
            } else {
                on_its_card(&asked)
            };
            let other = |app: &mut App| {
                if waiting_first {
                    open_card(app);
                } else {
                    open_waiting(app);
                }
            };
            let yes = |app: &mut App| {
                let given = answer(&press(app, KeyCode::Char('y')));
                given.or_else(|| answer(&press(app, KeyCode::Char('1'))))
            };
            assert!(yes(&mut app).is_some(), "{kind}");
            other(&mut app);
            assert_eq!(yes(&mut app), None, "{kind}: its answer is on its way");

            app.update(Msg::Answered {
                id: 9,
                reply: Err("forged is busy".into()),
            });
            other(&mut app);
            assert!(yes(&mut app).is_some(), "{kind}: refused, it's yours again");

            // Another terminal or the phone was first.
            app.update(Msg::Asks(Vec::new()));
            other(&mut app);
            assert_eq!(yes(&mut app), None, "{kind}: it's gone");
        }
    }
}
