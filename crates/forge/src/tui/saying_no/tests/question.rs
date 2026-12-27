//! A bot's question: a choice picked by its number, or `e` and your answer
//! in words, which goes the way of a no with why.

use super::*;
use forge_proto::QuestionAsk;

const ANSWER: &str = "white, but only on the cart";

/// designer's question 9 with `choices`, asked in `place`.
pub(crate) fn question_in(place: &str, choices: &[&str]) -> ApprovalInfo {
    ApprovalInfo {
        requested_by: "designer".into(),
        ask: Ask::Question(QuestionAsk {
            about: "the button".into(),
            question: "Which button goes on the cart page?".into(),
            choices: choices.iter().map(ToString::to_string).collect(),
            tainted: false,
        }),
        ..ask(9, place, "", &[])
    }
}

const CHOICES: [&str; 2] = ["black, as Apple's guide shows it", "white with an outline"];

fn asked_in_a_chat(choices: &[&str]) -> App {
    let mut app = in_shop();
    resize(&mut app, SMALL);
    show(&mut app, vec![question_in("shop", choices)]);
    app
}

fn asked_on_a_card(choices: &[&str]) -> App {
    let mut app = ended_twice();
    show(&mut app, vec![question_in("#80", choices)]);
    app
}

pub(crate) fn asked_on_waiting(choices: &[&str]) -> App {
    let mut app = asked_on_a_card(choices);
    app.open_waiting();
    settle(&mut app);
    app
}

/// The app where a question with these choices is, and the place it's asked
/// in.
type There = (fn(&[&str]) -> App, &'static str);

const THERE: [There; 3] = [
    (asked_in_a_chat, "shop"),
    (asked_on_a_card, "#80"),
    (asked_on_waiting, "#80"),
];

/// `app` after `e`, with `words` written.
pub(crate) fn answering(mut app: App, words: &str) -> App {
    assert_eq!(press(&mut app, KeyCode::Char('e')), []);
    assert!(app.no_to().is_some(), "what follows is no message");
    type_text(&mut app, words);
    app
}

#[test]
fn a_choice_is_picked_by_its_number_and_no_other_key_answers() {
    for (there, _) in THERE {
        for (key, choice) in [('1', 1), ('2', 2)] {
            let mut app = there(&CHOICES);
            let sent = press(&mut app, KeyCode::Char(key));
            assert_eq!(sent, [Effect::Request(Request::Pick { id: 9, choice })]);
            assert!(app.asks.answering(9));
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "once");
        }
        for key in ['y', 'n', '3', '4'] {
            let mut app = there(&CHOICES);
            let sent = press(&mut app, KeyCode::Char(key));
            assert!(!sent.iter().any(answers_or_posts), "{key}: {sent:?}");
            assert_eq!(app.no_to(), None, "{key}");
            assert!(!app.asks.answering(9), "{key}");
        }
    }
    let mut open = asked_in_a_chat(&[]);
    assert_eq!(press(&mut open, KeyCode::Char('1')), []);
}

/// The next question stands where the answered one did: the key that answered
/// that, pressed twice, isn't its answer until it has been seen.
#[test]
fn a_key_pressed_twice_doesnt_answer_the_next_question() {
    for (there, place) in THERE {
        let next = || ApprovalInfo {
            id: 10,
            ..question_in(place, &CHOICES)
        };
        let answered_the_first = || {
            let mut app = there(&CHOICES);
            show(&mut app, vec![question_in(place, &CHOICES), next()]);
            let sent = press(&mut app, KeyCode::Char('2'));
            assert_eq!(sent, [Effect::Request(Request::Pick { id: 9, choice: 2 })]);
            app.update(Msg::Asks(vec![next()]));
            assert_eq!(app.card().map(|ask| ask.id), Some(10), "{place}");
            app
        };
        for drawn in [false, true] {
            let mut app = answered_the_first();
            if drawn {
                app.drawn(Instant::now());
            }
            let sent = press(&mut app, KeyCode::Char('2'));
            assert!(!sent.iter().any(answers_or_posts), "{place}: {sent:?}");
            assert!(!app.asks.answering(10), "{place}, drawn: {drawn}");
        }
        let mut app = answered_the_first();
        settle(&mut app);
        let sent = press(&mut app, KeyCode::Char('2'));
        let second = Effect::Request(Request::Pick { id: 10, choice: 2 });
        assert_eq!(sent, [second], "{place}: seen, it's answered");
    }
}

#[test]
fn in_a_chat_the_arrows_pick_a_choice_and_enter_gives_it() {
    let mut app = asked_in_a_chat(&CHOICES);
    assert_eq!(press(&mut app, KeyCode::Enter), [], "nothing is picked yet");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    let second = Effect::Request(Request::Pick { id: 9, choice: 2 });
    assert_eq!(press(&mut app, KeyCode::Enter), [second]);

    let mut app = asked_in_a_chat(&CHOICES);
    press(&mut app, KeyCode::Up);
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    assert!(app.no_to().is_some(), "the last is your own words");
}

#[test]
fn a_pick_forged_refuses_gives_the_question_back() {
    let mut app = asked_on_waiting(&CHOICES);
    press(&mut app, KeyCode::Char('1'));
    app.update(Msg::Answered {
        id: 9,
        reply: Err("forged is busy".into()),
    });
    settle(&mut app);
    let again = Effect::Request(Request::Pick { id: 9, choice: 1 });
    assert_eq!(press(&mut app, KeyCode::Char('1')), [again]);
}

#[test]
fn your_own_words_are_the_answer_wherever_its_asked() {
    for (there, _) in THERE {
        for choices in [&CHOICES[..], &[]] {
            let mut app = answering(there(choices), ANSWER);
            let sent = press(&mut app, KeyCode::Enter);
            assert!(no_with(&sent, 9, ANSWER), "{sent:?}");
            assert!(app.asks.answering(9) && app.no_to().is_none());
        }
    }
}

/// A plain `⏎` says no to a permission, and nothing to a question.
#[test]
fn an_empty_answer_isnt_sent() {
    for (there, _) in THERE {
        for blank in ["", "  "] {
            let mut app = answering(there(&CHOICES), blank);
            assert_eq!(press(&mut app, KeyCode::Enter), []);
            assert_eq!(app.no_to().map(|to| to.id), Some(9), "still writing");
        }
    }
}

#[test]
fn an_answer_you_leave_is_there_at_the_next_e() {
    for (there, _) in THERE {
        let mut app = answering(there(&CHOICES), ANSWER);
        assert_eq!(press(&mut app, KeyCode::Esc), []);
        assert_eq!((app.no_to(), app.live_card()), (None, Some(9)));
        assert_eq!(answering(app, "").composer.text(), ANSWER);
    }
}

/// So too many words are yours again, with forged's reason beside them.
#[test]
fn an_answer_forged_refuses_is_in_the_prompt_again() {
    let why = "the words are too long; at most 4000 characters";
    for (there, _) in THERE {
        let mut app = answering(there(&CHOICES), ANSWER);
        let sent = press(&mut app, KeyCode::Enter);
        refused(&mut app, sent, why);
        assert_eq!(app.composer.text(), ANSWER);
        assert_shows(&app, &format!("× {why}"));
        assert!(!app.asks.answering(9), "it still asks");
    }
}

#[test]
fn what_came_of_an_answer_is_said_as_of_an_answer() {
    for (there, place) in THERE {
        // You went on, so the words wait with the question.
        let mut app = answering(there(&CHOICES), ANSWER);
        let sent = press(&mut app, KeyCode::Enter);
        app.go_to_chat(LEAD_CHAT, Focus::Typing);
        press(&mut app, KeyCode::Char('x'));
        refused(&mut app, sent, "forged is busy");
        assert_eq!(
            said_in(&app, place),
            "Your answer to designer wasn't sent: forged is busy. Your words are there when you \
             press e on its question."
        );
        // Its run was stopped.
        let mut app = answering(there(&CHOICES), ANSWER);
        app.update(Msg::Asks(Vec::new()));
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            said_in(&app, place),
            format!(
                "Your answer to designer wasn't sent: its question is gone. You wrote: {ANSWER}"
            )
        );
    }
}

/// The words are for the question they were written to: another of the same
/// bot's is another question.
#[test]
fn another_question_of_the_same_bot_takes_none_of_the_words() {
    let mut app = answering(asked_on_a_card(&CHOICES), ANSWER);
    let another = ApprovalInfo {
        id: 10,
        ..question_in("#80", &CHOICES)
    };
    show(&mut app, vec![another]);
    assert_eq!(press(&mut app, KeyCode::Enter), []);
    press(&mut app, KeyCode::Esc);
    assert_eq!(answering(app, "").composer.text(), "");
}

#[test]
fn the_footer_and_the_prompt_say_whats_answered() {
    let numbered = |n: usize| hint_line(&asked_on_waiting(&["a", "b", "c"][..n]));
    assert!(numbered(3).contains("1–3, e answer"), "{}", numbered(3));
    assert!(numbered(1).contains("1, e answer"), "{}", numbered(1));
    assert!(numbered(0).contains("e answer in words"), "{}", numbered(0));
    let in_chat = hint_line(&asked_in_a_chat(&CHOICES));
    assert_eq!(in_chat, "↑/↓ pick · 1–2, e answer · esc back");
    for (there, _) in THERE {
        let app = answering(there(&CHOICES), "");
        assert_eq!(hint_line(&app), "⏎ send answer · esc back");
        assert_shows(&app, "Your answer to designer");
        assert_shows(&app, "words designer goes on with what you write");
    }
    let app = answering(asked_on_a_card(&CHOICES), "@qa has it");
    assert_shows(&app, "words designer goes on, qa isn't started");
}
